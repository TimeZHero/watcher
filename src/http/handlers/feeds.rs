use std::collections::BTreeMap;

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde::Serialize;

use super::notify;
use crate::actions;
use crate::actions::feeds::{EditError, FeedChanges, NewFeed, WatchError, Watching};
use crate::models::Feed;
use crate::support::feed_credentials::{Credentials, CredentialsError, Kind, Parts};
use crate::support::feed_document;
use crate::support::feed_script::{self, ScriptFeed};
use crate::support::github_issues;
use crate::support::github_releases::{self, Collects};

/// Where a feed's entries come from, without the address itself.
#[derive(Serialize)]
struct Source {
    /// `owner/repo` for a GitHub repository, `owner/repo#123` for an issue, the host for any other feed.
    label: String,
    collects: Option<Collects>,
    is_issue: bool,
}

impl Source {
    fn of(url: &str) -> Self {
        if let Some(issue) = github_issues::issue(url) {
            return Self {
                label: issue.slug(),
                collects: None,
                is_issue: true,
            };
        }

        match github_releases::watched(url) {
            Some((repository, collects)) => Self {
                label: repository.slug(),
                collects: Some(collects),
                is_issue: false,
            },
            None => Self {
                label: feed_document::host(url).to_owned(),
                collects: None,
                is_issue: false,
            },
        }
    }
}

#[derive(Serialize)]
struct FeedRow {
    id: i64,
    title: String,
    folder: Option<String>,
    source: Source,
    site_url: Option<String>,
    has_script: bool,
    has_credentials: bool,
    is_paused: bool,
    entries: u64,
    last_fetched_at: Option<Timestamp>,
    last_error: Option<String>,
}

pub async fn index() -> laravel::Result<Page> {
    let feeds: Vec<FeedRow> = Feed::query()
        .with_count(Feed::entries)
        .scope(Feed::by_title)
        .get()
        .await?
        .into_iter()
        .map(|feed| FeedRow {
            id: feed.id,
            entries: feed.entries.count(),
            has_script: feed.script.is_some(),
            has_credentials: feed.credentials.is_some(),
            is_paused: feed.paused_at.is_some(),
            source: Source::of(&feed.url),
            title: feed.title,
            folder: feed.folder,
            site_url: feed.site_url,
            last_fetched_at: feed.last_fetched_at,
            last_error: feed.last_error,
        })
        .collect();

    Ok(inertia::render("Feeds/Index", props! { feeds }))
}

#[laravel::input]
#[validate(anyone)]
pub struct StoreFeed {
    #[validate(required, max_length(2048))]
    url: String,
    #[validate(max_length(100))]
    folder: Option<String>,
    #[validate(one_of([Collects::Releases, Collects::Tags]))]
    collects: Option<Collects>,
    #[validate(one_of([Kind::None, Kind::Basic, Kind::Bearer, Kind::Header]))]
    auth_kind: Option<Kind>,
    auth_username: Option<String>,
    auth_password: Option<String>,
    auth_token: Option<String>,
    auth_name: Option<String>,
    auth_value: Option<String>,
}

/// The input a problem with the credentials belongs to.
fn credentials_input(error: &CredentialsError) -> String {
    format!("auth_{}", error.field())
}

pub async fn store(Valid(input): Valid<StoreFeed>) -> laravel::Result<Redirect> {
    let parts = Parts {
        kind: input.auth_kind,
        username: input.auth_username,
        password: input.auth_password,
        token: input.auth_token,
        name: input.auth_name,
        value: input.auth_value,
    };
    let credentials = match parts.credentials() {
        Ok(credentials) => credentials,
        Err(error) => invalid!(credentials_input(&error) => error.to_string()),
    };
    let new = NewFeed {
        input: &input.url,
        collects: input.collects.unwrap_or_default(),
        folder: input.folder.as_deref(),
        credentials,
        ..NewFeed::default()
    };

    match actions::feeds::watch(new).await? {
        Ok(Watching {
            feed,
            tags_instead: true,
            ..
        }) => notify(
            "info",
            format!("{} has never published a release, so its tags are watched.", feed.title),
        )?,
        Ok(Watching { feed, .. }) => notify("success", format!("Now watching {}.", feed.title))?,
        Err(error @ WatchError::AlreadyWatched) => notify("info", error.to_string())?,
        Err(WatchError::Credentials(error)) => invalid!(credentials_input(&error) => error.to_string()),
        Err(error) => invalid!(url => error.to_string()),
    }

    Ok(Redirect::to("/feeds"))
}

#[derive(Serialize)]
struct EditedFeed {
    id: i64,
    title: String,
    folder: Option<String>,
    source: Source,
    site_url: Option<String>,
    script: Option<String>,
    /// What a script reads from the feed's sample entry, by name; `None` for a feed without entries.
    sample: Option<BTreeMap<String, String>>,
    /// How the feed signs in, never with what; `None` also when the stored credentials cannot be read.
    auth_kind: Option<Kind>,
    is_paused: bool,
    last_fetched_at: Option<Timestamp>,
    last_error: Option<String>,
}

fn stored_kind(feed: &Feed) -> Option<Kind> {
    Credentials::open_stored(feed.credentials.as_deref())
        .ok()
        .flatten()
        .map(|credentials| credentials.kind())
}

pub async fn edit(feed: Feed) -> laravel::Result<Page> {
    let folders = actions::feeds::folders().await?;
    let sample = actions::feeds::sample(&feed).await?.map(|sample| {
        let mut values = feed_script::readable(&ScriptFeed::from(&feed), &sample.item);
        if sample.is_stored_entry {
            values.retain(|name, _| !actions::feeds::NOT_STORED.contains(&name.as_str()));
        }
        values
    });
    let feed = EditedFeed {
        id: feed.id,
        source: Source::of(&feed.url),
        auth_kind: stored_kind(&feed),
        sample,
        title: feed.title,
        folder: feed.folder,
        site_url: feed.site_url,
        script: feed.script,
        is_paused: feed.paused_at.is_some(),
        last_fetched_at: feed.last_fetched_at,
        last_error: feed.last_error,
    };

    Ok(inertia::render("Feeds/Edit", props! { feed, folders }))
}

#[laravel::input]
#[validate(anyone)]
pub struct UpdateFeed {
    #[validate(required, max_length(255))]
    title: String,
    #[validate(max_length(100))]
    folder: Option<String>,
    #[validate(max_length(20000))]
    script: Option<String>,
    #[validate(one_of([Collects::Releases, Collects::Tags]))]
    collects: Option<Collects>,
    #[validate(one_of([Kind::None, Kind::Basic, Kind::Bearer, Kind::Header]))]
    auth_kind: Option<Kind>,
    auth_username: Option<String>,
    auth_password: Option<String>,
    auth_token: Option<String>,
    auth_name: Option<String>,
    auth_value: Option<String>,
}

pub async fn update(mut feed: Feed, Valid(input): Valid<UpdateFeed>) -> laravel::Result<Redirect> {
    let parts = Parts {
        kind: input.auth_kind,
        username: input.auth_username,
        password: input.auth_password,
        token: input.auth_token,
        name: input.auth_name,
        value: input.auth_value,
    };
    let credentials = match parts.change(stored_kind(&feed)) {
        Ok(change) => change,
        Err(error) => invalid!(credentials_input(&error) => error.to_string()),
    };
    let changes = FeedChanges {
        title: Some(&input.title),
        // An empty input arrives as nothing
        folder: Some(input.folder.as_deref().unwrap_or_default()),
        script: input.script,
        collects: input.collects,
        credentials,
    };

    match actions::feeds::edit(&mut feed, changes).await? {
        Ok(_) => {}
        Err(EditError::Credentials(error)) => invalid!(credentials_input(&error) => error.to_string()),
        Err(EditError::Collect(error)) => invalid!(collects => error.to_string()),
        Err(EditError::Script(error)) => invalid!(script => error.to_string()),
    }

    notify("success", format!("Saved {}.", feed.title))?;

    Ok(Redirect::to("/feeds"))
}

pub async fn destroy(feed: Feed) -> laravel::Result<Redirect> {
    let title = feed.title.clone();
    actions::feeds::unsubscribe(feed).await?;

    notify("success", format!("Stopped watching {title}."))?;

    Ok(Redirect::to("/feeds"))
}
