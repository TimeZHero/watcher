use laravel::db::col;
use laravel::model::{create, row, update};
use laravel::prelude::*;
use laravel::task;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Entry, Feed};
use crate::support::feed_credentials::{Change, Credentials, CredentialsError};
use crate::support::feed_document::{self, FeedDocument, FeedError, FeedItem, Fetched, Validators};
use crate::support::feed_script::{self, MAX_SCRIPT_CHARACTERS, ScriptError, ScriptFeed, ScriptOutcome};
use crate::support::github_issues::{self, Issue};
use crate::support::github_releases::{self, Collects, Repository};
use crate::support::html;

const CONCURRENT_REFRESHES: usize = 8;
pub const ENTRIES_PER_FEED: usize = 10;
const REFRESH_AFTER_HOURS: i64 = 6;
/// How long a feed that cannot be reached is tried again at every tick before the failure is shown.
const UNREACHABLE_GRACE_MINUTES: i64 = 60;
/// How often it is tried again after that, for as long as it stays unreachable.
const UNREACHABLE_RETRY_MINUTES: i64 = 5;
/// A sample only has to show what a script sees, not the whole article.
const MAX_SAMPLE_CONTENT_CHARACTERS: usize = 20_000;
const MAX_OVERFLOW: u64 = 1_000;
pub const MAX_WATCHLIST_FEEDS: usize = 500;
pub const MAX_FOLDER_CHARACTERS: usize = 100;

/// Every feed with its script, as exported to and imported from a file.
#[derive(Debug, Deserialize, PartialEq, Serialize)]
pub struct Watchlist {
    pub feeds: Vec<WatchlistFeed>,
}

#[derive(Debug, Deserialize, PartialEq, Serialize)]
pub struct WatchlistFeed {
    pub url: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub script: Option<String>,
    /// Empty for a feed in no folder. Left out of older files, which then leave a feed where it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// Left out of older files, which then leave a feed as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paused: Option<bool>,
}

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Import {
    pub added: usize,
    pub updated: usize,
    /// Why each feed that was left out was left out.
    pub skipped: Vec<String>,
}

#[derive(Debug, PartialEq)]
pub enum Refresh {
    Completed {
        kept: usize,
        discarded: usize,
    },
    /// The server said the feed is the one already stored, so nothing was read again.
    Unchanged,
    Failed(String),
}

/// Who wanted a refresh: the owner, who is told at once why it failed, or the clock.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Trigger {
    Owner,
    Clock,
}

/// The GitHub repository a person typed, as `owner/repo` or its page URL.
fn typed_repository(input: &str) -> Option<Repository<'_>> {
    let (owner, name) = input
        .strip_prefix("https://github.com/")
        .or_else(|| (!input.contains("://")).then_some(input))?
        .trim_end_matches('/')
        .split_once('/')?;

    named_repository(owner, name)
}

fn named_repository<'input>(owner: &'input str, name: &'input str) -> Option<Repository<'input>> {
    let is_slug = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || "-_.".contains(character))
            && part.chars().any(|character| character != '.')
    };

    (is_slug(owner) && is_slug(name)).then_some(Repository { owner, name })
}

/// The GitHub issue or pull request a person typed, as `owner/repo#123` or the address of any of its pages.
fn typed_issue(input: &str) -> Option<Issue<'_>> {
    let (owner, name, number) = match input.strip_prefix("https://github.com/") {
        Some(address) => {
            let mut parts = address.split(['?', '#']).next()?.split('/');
            let (owner, name, kind, number) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
            if !["issues", "pull"].contains(&kind) {
                return None;
            }
            (owner, name, number)
        }
        None => {
            let (repository, number) = input.split_once('#')?;
            let (owner, name) = repository.split_once('/')?;
            (owner, name, number)
        }
    };

    Some(Issue {
        repository: named_repository(owner, name)?,
        number: number.parse().ok()?,
    })
}

/// Turns what a person types into a feed address: a feed URL as is, a GitHub repository
/// into the address that collects its releases or its tags, and an issue into its own.
pub fn feed_url(input: &str, collects: Collects) -> Option<String> {
    let input = input.trim();

    if let Some(issue) = typed_issue(input) {
        return Some(issue.api_url());
    }
    if let Some(repository) = typed_repository(input) {
        return Some(repository.feed_url(collects));
    }

    (input.starts_with("https://") || input.starts_with("http://")).then(|| input.to_owned())
}

#[derive(Debug, thiserror::Error)]
pub enum WatchError {
    #[error(
        "Enter a feed URL starting with http:// or https://, a GitHub repository as owner/repo, or the address of a GitHub issue."
    )]
    NotAnAddress,
    #[error("You're already watching that feed.")]
    AlreadyWatched,
    #[error(transparent)]
    Script(#[from] ScriptError),
    #[error(transparent)]
    Credentials(#[from] CredentialsError),
    #[error(transparent)]
    Unavailable(#[from] FeedError),
}

/// What a person asks for when they start watching a feed.
#[derive(Default)]
pub struct NewFeed<'input> {
    /// A feed URL, a GitHub repository or a GitHub issue, as typed.
    pub input: &'input str,
    pub collects: Collects,
    /// Replaces the title the feed gives itself.
    pub title: Option<&'input str>,
    pub folder: Option<&'input str>,
    pub script: Option<String>,
    pub credentials: Option<Credentials>,
}

#[derive(Debug)]
pub struct Watching {
    pub feed: Feed,
    /// Releases were asked for, but the repository publishes none, so its tags are watched.
    pub tags_instead: bool,
    /// How storing what the feed served went: its script may fail on the first entries.
    pub refresh: Refresh,
}

/// Starts watching what a person typed: a feed URL, a GitHub repository or an issue. A repository
/// that has never published a release is watched through its tags, whatever was asked.
/// The feed is fetched once, and nothing is stored when it cannot be.
pub async fn watch(new: NewFeed<'_>) -> laravel::Result<Result<Watching, WatchError>> {
    let Some(url) = watchable(feed_url(new.input, new.collects)) else {
        return Ok(Err(WatchError::NotAnAddress));
    };
    if is_watched(&url).await? {
        return Ok(Err(WatchError::AlreadyWatched));
    }

    let script = new.script.filter(|script| !script.trim().is_empty());
    if let Some(script) = &script
        && let Err(error) = feed_script::check(script)
    {
        return Ok(Err(error.into()));
    }
    if new.credentials.is_some()
        && let Err(error) = Credentials::check_address(&url)
    {
        return Ok(Err(error.into()));
    }
    let subscription = Subscription {
        title: new.title,
        folder: folder_named(new.folder.unwrap_or_default(), None).await?,
        script,
        credentials: new.credentials,
    };

    let (document, validators) = match fetch_with_validators(&url, subscription.credentials.as_ref()).await {
        Ok(fetched) => fetched,
        Err(error) => return Ok(Err(error.into())),
    };

    let tags_url = typed_repository(new.input.trim())
        .filter(|_| new.collects == Collects::Releases && document.items.is_empty())
        .map(|repository| repository.tags_url());
    let Some(tags_url) = tags_url else {
        return Ok(Ok(subscribe(&url, document, validators, subscription, false).await?));
    };

    tracing::info!(
        host = feed_document::host(&url),
        "repository has no releases, watching its tags"
    );
    if is_watched(&tags_url).await? {
        return Ok(Err(WatchError::AlreadyWatched));
    }
    match fetch_with_validators(&tags_url, subscription.credentials.as_ref()).await {
        Ok((tags, validators)) => Ok(Ok(subscribe(&tags_url, tags, validators, subscription, true).await?)),
        Err(error) => Ok(Err(error.into())),
    }
}

/// What a new feed is created with, besides what its address serves.
struct Subscription<'input> {
    title: Option<&'input str>,
    folder: Option<String>,
    script: Option<String>,
    credentials: Option<Credentials>,
}

/// Every folder in use, alphabetically whatever the case.
pub async fn folders() -> laravel::Result<Vec<String>> {
    folders_except(None).await
}

async fn folders_except(feed_id: Option<i64>) -> laravel::Result<Vec<String>> {
    let mut folders: Vec<String> = Feed::query()
        .filter(Feed::folder.is_not_null())
        .get()
        .await?
        .into_iter()
        .filter(|feed| Some(feed.id) != feed_id)
        .filter_map(|feed| feed.folder)
        .collect();
    folders.sort_by_key(|folder| folder.to_lowercase());
    folders.dedup();

    Ok(folders)
}

/// The folder a typed name stands for, `None` when empty. A name another feed already uses in
/// another case is that folder, so "rust" and "Rust" do not become two.
async fn folder_named(name: &str, feed_id: Option<i64>) -> laravel::Result<Option<String>> {
    let name = name.trim();
    if name.is_empty() {
        return Ok(None);
    }
    let name = feed_document::truncate(name, MAX_FOLDER_CHARACTERS);
    let existing = folders_except(feed_id)
        .await?
        .into_iter()
        .find(|folder| folder.to_lowercase() == name.to_lowercase());

    Ok(Some(existing.unwrap_or(name)))
}

fn watchable(url: Option<String>) -> Option<String> {
    url.filter(|url| url.chars().count() <= feed_document::MAX_URL_CHARACTERS)
}

async fn is_watched(url: &str) -> laravel::Result<bool> {
    Feed::query().filter(Feed::url.eq(url)).exists().await
}

async fn fetch_with_validators(
    url: &str,
    credentials: Option<&Credentials>,
) -> Result<(FeedDocument, Validators), FeedError> {
    match feed_document::fetch_if_changed(url, &Validators::default(), credentials).await {
        Ok(Fetched::Changed { document, validators }) => Ok((document, validators)),
        Ok(Fetched::Unchanged) => Err(FeedError::Status(304)),
        Err(error) => {
            tracing::warn!(host = feed_document::host(url), %error, "feed could not be fetched");
            Err(error)
        }
    }
}

async fn subscribe(
    url: &str,
    document: FeedDocument,
    validators: Validators,
    subscription: Subscription<'_>,
    tags_instead: bool,
) -> laravel::Result<Watching> {
    let title = subscription
        .title
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .map(str::to_owned)
        .or_else(|| document.title.clone())
        .unwrap_or_else(|| url.to_owned());
    let credentials = subscription.credentials.as_ref().map(Credentials::seal).transpose()?;
    let mut feed = create!(Feed {
        url,
        title: feed_document::truncate(&title, 255),
        folder: subscription.folder,
        site_url: document.site_url.clone(),
        script: subscription.script,
        credentials,
    })
    .await?;
    tracing::info!(
        feed = feed.id,
        host = feed_document::host(url),
        authenticated = feed.credentials.is_some(),
        "subscribed to feed"
    );

    let refresh = apply(&mut feed, document, validators).await?;

    Ok(Watching {
        feed,
        tags_instead,
        refresh,
    })
}

#[derive(Debug, thiserror::Error)]
pub enum CollectError {
    #[error("Only a GitHub repository can switch between releases and tags.")]
    NotARepository,
    #[error("You're already watching that repository's {0}.")]
    AlreadyWatched(&'static str),
    #[error(transparent)]
    Unavailable(#[from] FeedError),
}

#[derive(Debug, thiserror::Error)]
pub enum EditError {
    #[error(transparent)]
    Script(#[from] ScriptError),
    #[error(transparent)]
    Collect(#[from] CollectError),
    #[error(transparent)]
    Credentials(#[from] CredentialsError),
}

/// What an edit changes about a feed; whatever is left out stays as it is.
#[derive(Default)]
pub struct FeedChanges<'input> {
    pub title: Option<&'input str>,
    /// Moves the feed to another folder; empty takes it out of its folder.
    pub folder: Option<&'input str>,
    /// Replaces the script; empty removes it.
    pub script: Option<String>,
    /// For a GitHub feed: what it collects.
    pub collects: Option<Collects>,
    pub credentials: Change,
}

/// The other address of a GitHub feed and what it serves, fetched before anything is changed.
struct Move {
    url: String,
    collects: Collects,
    document: FeedDocument,
    validators: Validators,
}

/// `None` when the feed already collects what was asked for.
async fn plan_move(
    feed: &Feed,
    collects: Collects,
    credentials: &Result<Option<Credentials>, CredentialsError>,
) -> laravel::Result<Result<Option<Move>, EditError>> {
    let Some((repository, current)) = github_releases::watched(&feed.url) else {
        return Ok(Err(CollectError::NotARepository.into()));
    };
    if current == collects {
        return Ok(Ok(None));
    }
    let credentials = match credentials {
        Ok(credentials) => credentials.as_ref(),
        Err(error) => return Ok(Err(error.clone().into())),
    };

    let url = repository.feed_url(collects);
    if is_watched(&url).await? {
        let name = match collects {
            Collects::Releases => "releases",
            Collects::Tags => "tags",
        };
        return Ok(Err(CollectError::AlreadyWatched(name).into()));
    }

    Ok(match fetch_with_validators(&url, credentials).await {
        Ok((document, validators)) => Ok(Some(Move {
            url,
            collects,
            document,
            validators,
        })),
        Err(error) => Err(CollectError::from(error).into()),
    })
}

/// Moves a GitHub feed between its releases and its tags. Entries the new address still
/// serves keep their read state; the others are deleted, so tags without a release do
/// not crowd releases out of the entries a feed keeps.
async fn carry_out(feed: &mut Feed, planned: Move) -> laravel::Result<Refresh> {
    rekey(feed, &planned.document.items).await?;
    update!(feed {
        url: planned.url,
        site_url: planned.document.site_url.clone(),
    })
    .await?;
    tracing::info!(feed = feed.id, collects = ?planned.collects, "feed moved to another github address");

    apply(feed, planned.document, planned.validators).await
}

/// The two GitHub addresses identify an entry differently but link to the same page.
async fn rekey(feed: &Feed, items: &[FeedItem]) -> laravel::Result<()> {
    let stored = Entry::query().filter(Entry::feed_id.eq(feed.id)).get().await?;
    let mut dropped = Vec::new();

    for mut entry in stored {
        match items.iter().find(|item| item.url == entry.url) {
            Some(item) => {
                update!(entry {
                    guid: item.guid.clone()
                })
                .await?
            }
            None => dropped.push(entry.id),
        }
    }
    if !dropped.is_empty() {
        Entry::query().filter(Entry::id.is_in(&dropped)).delete().await?;
    }

    Ok(())
}

/// Fetches the feed, runs its script and stores the result. A feed that cannot be
/// fetched or whose script fails keeps its entries and records why in `last_error`.
/// A feed the server says did not change since it was last stored is not read again.
pub async fn refresh(feed: &mut Feed) -> laravel::Result<Refresh> {
    refresh_for(feed, Trigger::Owner).await
}

async fn refresh_for(feed: &mut Feed, trigger: Trigger) -> laravel::Result<Refresh> {
    tracing::info!(
        feed = feed.id,
        host = feed_document::host(&feed.url),
        ?trigger,
        "refreshing feed"
    );
    let known = Validators {
        etag: feed.etag.clone(),
        last_modified: feed.last_modified.clone(),
    };
    let credentials = match Credentials::open_stored(feed.credentials.as_deref()) {
        Ok(credentials) => credentials,
        Err(error) => return fail(feed, error.to_string()).await,
    };

    match feed_document::fetch_if_changed(&feed.url, &known, credentials.as_ref()).await {
        Ok(Fetched::Changed { document, validators }) => apply(feed, document, validators).await,
        Ok(Fetched::Unchanged) => {
            update!(feed {
                last_error: None::<String>,
                last_fetched_at: laravel::now(),
                unreachable_since: None::<Timestamp>,
            })
            .await?;
            tracing::info!(feed = feed.id, "feed refreshed: unchanged");

            Ok(Refresh::Unchanged)
        }
        Err(FeedError::Unreachable) => fail_unreachable(feed, trigger).await,
        Err(error) => fail(feed, error.to_string()).await,
    }
}

/// The validators are stored only here, with the entries they stand for: a feed whose
/// script failed is read again next time.
async fn apply(feed: &mut Feed, document: FeedDocument, validators: Validators) -> laravel::Result<Refresh> {
    let document = follow_issue(feed, document).await?;
    // Kept even when the script fails, which is when trying changes to it matters most
    if let Some(sample) = served_sample(&document.items)? {
        update!(feed { sample: Some(sample) }).await?;
    }
    let outcome = match filter(&ScriptFeed::from(&*feed), feed.script.as_deref(), document) {
        Ok(outcome) => outcome,
        Err(message) => return fail(feed, message).await,
    };

    let (kept, discarded) = (outcome.kept.len(), outcome.discarded.len());
    store(feed, outcome).await?;
    update!(feed {
        last_error: None::<String>,
        last_fetched_at: laravel::now(),
        unreachable_since: None::<Timestamp>,
        etag: validators.etag,
        last_modified: validators.last_modified,
    })
    .await?;

    tracing::info!(feed = feed.id, kept, discarded, "feed refreshed");
    Ok(Refresh::Completed { kept, discarded })
}

/// What a script can read that is not kept with an entry.
pub const NOT_STORED: [&str; 2] = ["entry.categories", "entry.prerelease"];

/// The entry a feed's script is tried on while it is written.
pub struct Sample {
    pub item: FeedItem,
    /// Taken from the stored entries, which do not hold the `NOT_STORED` fields.
    pub is_stored_entry: bool,
}

/// The newest entry as served or, for a feed not read since samples are kept, the newest one stored.
pub async fn sample(feed: &Feed) -> laravel::Result<Option<Sample>> {
    if let Some(item) = feed.sample_item() {
        return Ok(Some(Sample {
            item,
            is_stored_entry: false,
        }));
    }

    Ok(newest_entry(feed).await?.map(|entry| Sample {
        item: FeedItem {
            guid: entry.guid,
            title: entry.title,
            url: entry.url,
            author: entry.author,
            content: entry.content,
            categories: Vec::new(),
            prerelease: false,
            published_at: entry.published_at,
        },
        is_stored_entry: true,
    }))
}

async fn newest_entry(feed: &Feed) -> laravel::Result<Option<Entry>> {
    Entry::query()
        .filter(Entry::feed_id.eq(feed.id))
        .order_by(Entry::published_at.desc())
        .order_by(Entry::id.desc())
        .first()
        .await
}

fn served_sample(items: &[FeedItem]) -> laravel::Result<Option<String>> {
    let Some(newest) = items.iter().max_by_key(|item| item.published_at) else {
        return Ok(None);
    };
    let mut newest = newest.clone();
    newest.content = newest
        .content
        .map(|content| feed_document::truncate(&content, MAX_SAMPLE_CONTENT_CHARACTERS));

    Ok(Some(serde_json::to_string(&newest)?))
}

async fn follow_issue(feed: &Feed, mut document: FeedDocument) -> laravel::Result<FeedDocument> {
    if github_issues::issue(&feed.url).is_none() {
        return Ok(document);
    }

    let newest = newest_entry(feed).await?;
    let newest = newest.as_ref().map(|entry| (entry.guid.as_str(), entry.published_at));
    let seen_at = laravel::now().timestamp();
    document.items = document
        .items
        .into_iter()
        .map(|item| github_issues::follow(item, newest, seen_at))
        .collect();

    Ok(document)
}

async fn fail(feed: &mut Feed, message: String) -> laravel::Result<Refresh> {
    tracing::warn!(feed = feed.id, error = %message, "feed refresh failed");
    update!(feed {
        last_error: Some(message.clone()),
        last_fetched_at: laravel::now(),
        unreachable_since: None::<Timestamp>,
    })
    .await?;

    Ok(Refresh::Failed(message))
}

/// The machine itself may be what is offline (asleep, or awake before its network), so the
/// feed is tried again shortly, and a refresh nobody asked for stays silent during the grace.
async fn fail_unreachable(feed: &mut Feed, trigger: Trigger) -> laravel::Result<Refresh> {
    let message = FeedError::Unreachable.to_string();
    let now = laravel::now().timestamp();
    let since = feed.unreachable_since.unwrap_or(now);
    let shown = trigger == Trigger::Owner || !within_grace(since, now);
    tracing::warn!(feed = feed.id, shown, "feed unreachable, it will be tried again");

    let last_error = if shown {
        Some(message.clone())
    } else {
        feed.last_error.clone()
    };
    update!(feed {
        last_error,
        last_fetched_at: laravel::now(),
        unreachable_since: Some(since),
    })
    .await?;

    Ok(Refresh::Failed(message))
}

fn within_grace(unreachable_since: Timestamp, now: Timestamp) -> bool {
    now.as_second() - unreachable_since.as_second() < UNREACHABLE_GRACE_MINUTES * 60
}

/// A feed is due `REFRESH_AFTER_HOURS` after its last refresh. One that could not be reached
/// is due at every check during the grace and every `UNREACHABLE_RETRY_MINUTES` after it.
fn is_due(feed: &Feed, now: Timestamp) -> bool {
    let Some(last_fetched_at) = feed.last_fetched_at else {
        return true;
    };
    let wait_seconds = match feed.unreachable_since {
        None => REFRESH_AFTER_HOURS * 60 * 60,
        Some(since) if within_grace(since, now) => 0,
        Some(_) => UNREACHABLE_RETRY_MINUTES * 60,
    };

    now.as_second() - last_fetched_at.as_second() >= wait_seconds
}

/// Stops the feed from being refreshed on its own or with every other feed. Its entries stay.
pub async fn pause(feed: &mut Feed) -> laravel::Result<()> {
    update!(feed {
        paused_at: laravel::now()
    })
    .await?;
    tracing::info!(feed = feed.id, "feed paused");

    Ok(())
}

/// Lets the feed be refreshed again and catches it up at once.
pub async fn resume(feed: &mut Feed) -> laravel::Result<Refresh> {
    unpause(feed).await?;

    refresh(feed).await
}

/// Lets the feed be refreshed again without fetching it, for a caller that just did or is about to.
pub async fn unpause(feed: &mut Feed) -> laravel::Result<()> {
    update!(feed {
        paused_at: None::<Timestamp>
    })
    .await?;
    tracing::info!(feed = feed.id, "feed resumed");

    Ok(())
}

/// Refreshes the feeds that are due. Checked often and compared with the clock, so a machine
/// that slept through a refresh, or woke up before its network, catches up shortly after.
pub async fn refresh_due() -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    let due_since = laravel::now().minus(REFRESH_AFTER_HOURS.hours()).timestamp();
    let feeds: Vec<Feed> = Feed::query()
        .filter(Feed::paused_at.is_null())
        .filter(
            Feed::last_fetched_at.is_null()
                | Feed::last_fetched_at.lt(due_since)
                | Feed::unreachable_since.is_not_null(),
        )
        .get()
        .await?
        .into_iter()
        .filter(|feed| is_due(feed, now))
        .collect();

    if feeds.is_empty() {
        return Ok(());
    }
    tracing::info!(feeds = feeds.len(), "refreshing feeds that are due");
    task::map(feeds, CONCURRENT_REFRESHES, async |mut feed| {
        refresh_for(&mut feed, Trigger::Clock).await
    })
    .await?;

    Ok(())
}

/// Refreshes every feed that is not paused.
pub async fn refresh_all() -> laravel::Result<()> {
    let feeds = Feed::query().filter(Feed::paused_at.is_null()).get().await?;
    tracing::info!(feeds = feeds.len(), "refreshing every feed");

    task::map(feeds, CONCURRENT_REFRESHES, async |mut feed| refresh(&mut feed).await).await?;

    Ok(())
}

/// Renames the feed, moves it to a folder, replaces its script or its credentials and, for a GitHub feed, changes
/// what it collects. Nothing is saved when the script does not compile, the credentials are
/// not usable or the feed cannot be moved. Whatever changed, the feed is fetched at most once.
pub async fn edit(feed: &mut Feed, changes: FeedChanges<'_>) -> laravel::Result<Result<Option<Refresh>, EditError>> {
    let script = changes.script.filter(|script| !script.trim().is_empty());
    if let Some(script) = &script
        && let Err(error) = feed_script::check(script)
    {
        return Ok(Err(error.into()));
    }

    let credentials = match &changes.credentials {
        Change::Keep => Credentials::open_stored(feed.credentials.as_deref()),
        Change::Remove => Ok(None),
        Change::Replace(credentials) => match Credentials::check_address(&feed.url) {
            Ok(()) => Ok(Some(credentials.clone())),
            Err(error) => return Ok(Err(error.into())),
        },
    };
    let planned = match changes.collects {
        Some(collects) => match plan_move(feed, collects, &credentials).await? {
            Ok(planned) => planned,
            Err(error) => return Ok(Err(error)),
        },
        None => None,
    };

    let script_changed = script != feed.script;
    let credentials_changed = changes.credentials != Change::Keep;
    let sealed = match &changes.credentials {
        Change::Keep => feed.credentials.clone(),
        Change::Remove => None,
        Change::Replace(credentials) => Some(credentials.seal()?),
    };
    let title = changes
        .title
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .map_or_else(|| feed.title.clone(), |title| feed_document::truncate(title, 255));
    let folder = match changes.folder {
        Some(name) => folder_named(name, Some(feed.id)).await?,
        None => feed.folder.clone(),
    };
    update!(feed {
        title,
        folder,
        script,
        credentials: sealed,
    })
    .await?;
    tracing::info!(
        feed = feed.id,
        script_changed,
        credentials_changed,
        moved = planned.is_some(),
        "feed updated"
    );

    if let Some(planned) = planned {
        return Ok(Ok(Some(carry_out(feed, planned).await?)));
    }
    if !script_changed && !credentials_changed {
        return Ok(Ok(None));
    }

    // The stored entries were chosen by the old script or served to the old credentials,
    // so the feed is read again even if it did not change
    update!(feed {
        etag: None::<String>,
        last_modified: None::<String>,
    })
    .await?;

    Ok(Ok(Some(refresh(feed).await?)))
}

pub async fn unsubscribe(feed: Feed) -> laravel::Result<()> {
    Entry::query().filter(Entry::feed_id.eq(feed.id)).delete().await?;
    tracing::info!(feed = feed.id, "feed removed");
    feed.delete().await?;

    Ok(())
}

pub async fn export() -> laravel::Result<Watchlist> {
    let feeds = Feed::query().scope(Feed::by_title).get().await?;
    tracing::info!(feeds = feeds.len(), "watchlist exported");

    Ok(Watchlist {
        feeds: feeds
            .into_iter()
            .map(|feed| WatchlistFeed {
                url: feed.url,
                title: Some(feed.title),
                script: feed.script,
                folder: Some(feed.folder.unwrap_or_default()),
                paused: Some(feed.paused_at.is_some()),
            })
            .collect(),
    })
}

/// Adds the watchlist's feeds and gives the ones already watched its titles and scripts.
/// Nothing is removed. New feeds are fetched afterwards; one that fails shows its error.
pub async fn import(watchlist: Watchlist) -> laravel::Result<Import> {
    tracing::info!(feeds = watchlist.feeds.len(), "importing watchlist");
    let mut import = Import::default();
    let mut added = Vec::new();

    for (position, listed) in watchlist.feeds.into_iter().enumerate() {
        let label = listed.title.clone().unwrap_or_else(|| format!("Feed {}", position + 1));
        let script = listed.script.filter(|script| !script.trim().is_empty());

        let Some(url) =
            watchable(feed_url(&listed.url, Collects::default())).filter(|url| feed_document::is_requestable(url))
        else {
            import
                .skipped
                .push(format!("{label}: not an address a feed can be requested from"));
            continue;
        };

        let script_problem = script.as_deref().and_then(|script| {
            if script.chars().count() > MAX_SCRIPT_CHARACTERS {
                Some("The script is too long.".to_owned())
            } else {
                feed_script::check(script).err().map(|error| error.to_string())
            }
        });
        if let Some(problem) = script_problem {
            import.skipped.push(format!("{label}: {problem}"));
            continue;
        }

        if let Some(mut feed) = Feed::query().filter(Feed::url.eq(&url)).first().await? {
            let changes = FeedChanges {
                title: listed.title.as_deref(),
                folder: listed.folder.as_deref(),
                script,
                ..FeedChanges::default()
            };
            let refreshed = match edit(&mut feed, changes).await? {
                Ok(refresh) => refresh.is_some(),
                Err(error) => {
                    import.skipped.push(format!("{label}: {error}"));
                    continue;
                }
            };
            match listed.paused {
                Some(true) if feed.paused_at.is_none() => pause(&mut feed).await?,
                Some(false) if feed.paused_at.is_some() && refreshed => unpause(&mut feed).await?,
                Some(false) if feed.paused_at.is_some() => {
                    resume(&mut feed).await?;
                }
                _ => {}
            }
            import.updated += 1;
            continue;
        }

        let title = listed.title.as_deref().map(str::trim).filter(|title| !title.is_empty());
        let mut feed = create!(Feed {
            title: feed_document::truncate(title.unwrap_or(&url), 255),
            folder: folder_named(listed.folder.as_deref().unwrap_or_default(), None).await?,
            url,
            script,
        })
        .await?;
        import.added += 1;

        if listed.paused == Some(true) {
            pause(&mut feed).await?;
        } else {
            added.push(feed);
        }
    }

    task::map(added, CONCURRENT_REFRESHES, async |mut feed| refresh(&mut feed).await).await?;
    tracing::info!(
        added = import.added,
        updated = import.updated,
        skipped = import.skipped.len(),
        "watchlist imported"
    );

    Ok(import)
}

/// What a script would keep and discard of what the address serves right now, without storing anything.
pub async fn preview(
    feed: &ScriptFeed,
    credentials: Option<&Credentials>,
    script: &str,
) -> Result<ScriptOutcome, String> {
    let document = feed_document::fetch(&feed.url, credentials)
        .await
        .map_err(|error| error.to_string())?;

    filter(feed, Some(script), document)
}

fn filter(feed: &ScriptFeed, script: Option<&str>, document: FeedDocument) -> Result<ScriptOutcome, String> {
    let Some(script) = script.filter(|script| !script.trim().is_empty()) else {
        return Ok(ScriptOutcome {
            kept: document.items,
            discarded: Vec::new(),
        });
    };

    feed_script::run(script, feed, document.items).map_err(|error| error.to_string())
}

/// Entries the script discards are deleted too, so a new script also applies to what is already stored.
async fn store(feed: &Feed, outcome: ScriptOutcome) -> laravel::Result<()> {
    store_kept(feed, outcome).await?;
    prune(feed).await
}

/// Deletes all but the feed's `ENTRIES_PER_FEED` newest entries, read or not.
async fn prune(feed: &Feed) -> laravel::Result<()> {
    let overflow: Vec<i64> = Entry::query()
        .filter(Entry::feed_id.eq(feed.id))
        .order_by(col("published_at").desc())
        .order_by(col("id").desc())
        .limit(MAX_OVERFLOW)
        .offset(ENTRIES_PER_FEED as u64)
        .pluck(Entry::id)
        .await?;

    if !overflow.is_empty() {
        Entry::query().filter(Entry::id.is_in(&overflow)).delete().await?;
        tracing::info!(feed = feed.id, pruned = overflow.len(), "old entries pruned");
    }

    Ok(())
}

async fn store_kept(feed: &Feed, outcome: ScriptOutcome) -> laravel::Result<()> {
    let discarded_guids: Vec<String> = outcome.discarded.into_iter().map(|item| item.guid).collect();
    if !discarded_guids.is_empty() {
        Entry::query()
            .filter(Entry::feed_id.eq(feed.id))
            .filter(Entry::guid.is_in(&discarded_guids))
            .delete()
            .await?;
    }

    if outcome.kept.is_empty() {
        return Ok(());
    }

    // Older items would only be stored to be pruned straight away
    let mut kept = outcome.kept;
    kept.sort_by_key(|item| std::cmp::Reverse(item.published_at));
    kept.truncate(ENTRIES_PER_FEED);

    let stored_at = laravel::now().timestamp();
    let rows = kept.into_iter().map(|item: FeedItem| {
        row!(Entry {
            feed_id: feed.id,
            guid: item.guid,
            title: item.title,
            url: item.url,
            author: item.author,
            content: item.content.as_deref().map(html::sanitize),
            published_at: item.published_at,
            created_at: stored_at,
            updated_at: stored_at,
        })
    });

    Entry::upsert(
        rows,
        (Entry::feed_id, Entry::guid),
        (
            Entry::title,
            Entry::url,
            Entry::author,
            Entry::content,
            Entry::published_at,
        ),
    )
    .await?;

    Ok(())
}
