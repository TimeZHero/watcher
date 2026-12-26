use laravel::db::col;
use laravel::model::{create, row, update};
use laravel::prelude::*;
use laravel::task;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Entry, Feed};
use crate::support::feed_document::{self, FeedDocument, FeedError, FeedItem};
use crate::support::feed_script::{self, MAX_SCRIPT_CHARACTERS, ScriptError, ScriptFeed, ScriptOutcome};
use crate::support::github_releases::{self, Collects, Repository};
use crate::support::html;

const CONCURRENT_REFRESHES: usize = 4;
pub const ENTRIES_PER_FEED: usize = 10;
const REFRESH_AFTER_HOURS: i64 = 6;
const MAX_OVERFLOW: u64 = 1_000;
pub const MAX_WATCHLIST_FEEDS: usize = 500;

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
    Completed { kept: usize, discarded: usize },
    Failed(String),
}

/// The GitHub repository a person typed, as `owner/repo` or its page URL.
fn typed_repository(input: &str) -> Option<Repository<'_>> {
    let (owner, name) = input
        .strip_prefix("https://github.com/")
        .or_else(|| (!input.contains("://")).then_some(input))?
        .trim_end_matches('/')
        .split_once('/')?;

    let is_slug = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || "-_.".contains(character))
            && part.chars().any(|character| character != '.')
    };

    (is_slug(owner) && is_slug(name)).then_some(Repository { owner, name })
}

/// Turns what a person types into a feed address: a feed URL as is, and a GitHub
/// repository into the address that collects its releases or its tags.
pub fn feed_url(input: &str, collects: Collects) -> Option<String> {
    let input = input.trim();

    if let Some(repository) = typed_repository(input) {
        return Some(repository.feed_url(collects));
    }

    (input.starts_with("https://") || input.starts_with("http://")).then(|| input.to_owned())
}

#[derive(Debug, thiserror::Error)]
pub enum WatchError {
    #[error("Enter a feed URL starting with http:// or https://, or a GitHub repository as owner/repo.")]
    NotAnAddress,
    #[error("You're already watching that feed.")]
    AlreadyWatched,
    #[error(transparent)]
    Unavailable(#[from] FeedError),
}

#[derive(Debug)]
pub struct Watching {
    pub feed: Feed,
    /// Releases were asked for, but the repository publishes none, so its tags are watched.
    pub tags_instead: bool,
}

/// Starts watching what a person typed: a feed URL or a GitHub repository. A repository
/// that has never published a release is watched through its tags, whatever was asked.
pub async fn watch(input: &str, collects: Collects) -> laravel::Result<Result<Watching, WatchError>> {
    let Some(url) = watchable(feed_url(input, collects)) else {
        return Ok(Err(WatchError::NotAnAddress));
    };
    if is_watched(&url).await? {
        return Ok(Err(WatchError::AlreadyWatched));
    }

    let document = match fetch(&url).await {
        Ok(document) => document,
        Err(error) => return Ok(Err(error.into())),
    };

    let tags_url = typed_repository(input.trim())
        .filter(|_| collects == Collects::Releases && document.items.is_empty())
        .map(|repository| repository.tags_url());
    let Some(tags_url) = tags_url else {
        return Ok(Ok(Watching {
            feed: subscribe(&url, document).await?,
            tags_instead: false,
        }));
    };

    tracing::info!(
        host = feed_document::host(&url),
        "repository has no releases, watching its tags"
    );
    if is_watched(&tags_url).await? {
        return Ok(Err(WatchError::AlreadyWatched));
    }
    match fetch(&tags_url).await {
        Ok(tags) => Ok(Ok(Watching {
            feed: subscribe(&tags_url, tags).await?,
            tags_instead: true,
        })),
        Err(error) => Ok(Err(error.into())),
    }
}

fn watchable(url: Option<String>) -> Option<String> {
    url.filter(|url| url.chars().count() <= feed_document::MAX_URL_CHARACTERS)
}

async fn is_watched(url: &str) -> laravel::Result<bool> {
    Feed::query().filter(Feed::url.eq(url)).exists().await
}

async fn fetch(url: &str) -> Result<FeedDocument, FeedError> {
    feed_document::fetch(url).await.inspect_err(|error| {
        tracing::warn!(host = feed_document::host(url), %error, "feed could not be fetched");
    })
}

async fn subscribe(url: &str, document: FeedDocument) -> laravel::Result<Feed> {
    let title = document.title.clone().unwrap_or_else(|| url.to_owned());
    let feed = create!(Feed {
        url,
        title: feed_document::truncate(&title, 255),
        site_url: document.site_url.clone(),
        last_fetched_at: laravel::now(),
    })
    .await?;

    let kept = document.items.len();
    store(
        &feed,
        ScriptOutcome {
            kept: document.items,
            discarded: Vec::new(),
        },
    )
    .await?;

    tracing::info!(
        feed = feed.id,
        host = feed_document::host(url),
        kept,
        "subscribed to feed"
    );
    Ok(feed)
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

/// Moves a GitHub feed between its releases and its tags. Entries the new address still
/// serves keep their read state; the others are deleted, so tags without a release do
/// not crowd releases out of the entries a feed keeps.
pub async fn collect(feed: &mut Feed, collects: Collects) -> laravel::Result<Result<Option<Refresh>, CollectError>> {
    let Some((repository, current)) = github_releases::watched(&feed.url) else {
        return Ok(Err(CollectError::NotARepository));
    };
    if current == collects {
        return Ok(Ok(None));
    }

    let url = repository.feed_url(collects);
    if is_watched(&url).await? {
        let name = match collects {
            Collects::Releases => "releases",
            Collects::Tags => "tags",
        };
        return Ok(Err(CollectError::AlreadyWatched(name)));
    }
    let document = match fetch(&url).await {
        Ok(document) => document,
        Err(error) => return Ok(Err(error.into())),
    };

    rekey(feed, &document.items).await?;
    update!(feed {
        url,
        site_url: document.site_url.clone(),
    })
    .await?;
    tracing::info!(feed = feed.id, ?collects, "feed moved to another github address");

    Ok(Ok(Some(apply(feed, document).await?)))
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
pub async fn refresh(feed: &mut Feed) -> laravel::Result<Refresh> {
    tracing::info!(feed = feed.id, host = feed_document::host(&feed.url), "refreshing feed");

    match feed_document::fetch(&feed.url).await {
        Ok(document) => apply(feed, document).await,
        Err(error) => fail(feed, error.to_string()).await,
    }
}

async fn apply(feed: &mut Feed, document: FeedDocument) -> laravel::Result<Refresh> {
    let outcome = match filter(&ScriptFeed::from(&*feed), feed.script.as_deref(), document) {
        Ok(outcome) => outcome,
        Err(message) => return fail(feed, message).await,
    };

    let (kept, discarded) = (outcome.kept.len(), outcome.discarded.len());
    store(feed, outcome).await?;
    update!(feed {
        last_error: None::<String>,
        last_fetched_at: laravel::now(),
    })
    .await?;

    tracing::info!(feed = feed.id, kept, discarded, "feed refreshed");
    Ok(Refresh::Completed { kept, discarded })
}

async fn fail(feed: &mut Feed, message: String) -> laravel::Result<Refresh> {
    tracing::warn!(feed = feed.id, error = %message, "feed refresh failed");
    update!(feed {
        last_error: Some(message.clone()),
        last_fetched_at: laravel::now(),
    })
    .await?;

    Ok(Refresh::Failed(message))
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
    update!(feed {
        paused_at: None::<Timestamp>
    })
    .await?;
    tracing::info!(feed = feed.id, "feed resumed");

    refresh(feed).await
}

/// Refreshes the feeds that have gone `REFRESH_AFTER_HOURS` without one. Checked often and
/// compared with the clock, so a machine that slept through a refresh catches up when it wakes.
pub async fn refresh_due() -> laravel::Result<()> {
    let due_since = laravel::now().minus(REFRESH_AFTER_HOURS.hours()).timestamp();
    let feeds = Feed::query()
        .filter(Feed::paused_at.is_null())
        .filter(Feed::last_fetched_at.is_null() | Feed::last_fetched_at.lt(due_since))
        .get()
        .await?;

    if feeds.is_empty() {
        return Ok(());
    }
    tracing::info!(feeds = feeds.len(), "refreshing feeds that are due");
    task::map(feeds, CONCURRENT_REFRESHES, async |mut feed| refresh(&mut feed).await).await?;

    Ok(())
}

/// Refreshes every feed that is not paused.
pub async fn refresh_all() -> laravel::Result<()> {
    let feeds = Feed::query().filter(Feed::paused_at.is_null()).get().await?;
    tracing::info!(feeds = feeds.len(), "refreshing every feed");

    task::map(feeds, CONCURRENT_REFRESHES, async |mut feed| refresh(&mut feed).await).await?;

    Ok(())
}

/// Renames the feed and replaces its script. A changed script is applied at once
/// by refreshing; a script that does not compile changes nothing.
pub async fn edit(
    feed: &mut Feed,
    title: Option<&str>,
    script: Option<String>,
) -> laravel::Result<Result<Option<Refresh>, ScriptError>> {
    let script = script.filter(|script| !script.trim().is_empty());

    if let Some(script) = &script
        && let Err(error) = feed_script::check(script)
    {
        return Ok(Err(error));
    }

    let script_changed = script != feed.script;
    let title = title
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .map_or_else(|| feed.title.clone(), |title| feed_document::truncate(title, 255));
    update!(feed { title, script }).await?;
    tracing::info!(feed = feed.id, script_changed, "feed updated");

    if !script_changed {
        return Ok(Ok(None));
    }

    Ok(Ok(Some(refresh(feed).await?)))
}

pub async fn unsubscribe(feed: Feed) -> laravel::Result<()> {
    Entry::query().filter(Entry::feed_id.eq(feed.id)).delete().await?;
    tracing::info!(feed = feed.id, "feed removed");
    feed.delete().await?;

    Ok(())
}

pub async fn export() -> laravel::Result<Watchlist> {
    let feeds = Feed::query().order_by(Feed::title).get().await?;
    tracing::info!(feeds = feeds.len(), "watchlist exported");

    Ok(Watchlist {
        feeds: feeds
            .into_iter()
            .map(|feed| WatchlistFeed {
                url: feed.url,
                title: Some(feed.title),
                script: feed.script,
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
            if let Err(error) = edit(&mut feed, listed.title.as_deref(), script).await? {
                import.skipped.push(format!("{label}: {error}"));
                continue;
            }
            match listed.paused {
                Some(true) if feed.paused_at.is_none() => pause(&mut feed).await?,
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
pub async fn preview(feed: &ScriptFeed, script: &str) -> Result<ScriptOutcome, String> {
    let document = feed_document::fetch(&feed.url)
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
        .get()
        .await?
        .into_iter()
        .map(|entry| entry.id)
        .collect();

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
