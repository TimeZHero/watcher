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
use crate::support::github_releases::{self, Collects};

/// Where a feed's entries come from, without the address itself.
#[derive(Serialize)]
struct Source {
    /// `owner/repo` for a GitHub repository, the host for any other feed.
    label: String,
    collects: Option<Collects>,
}

impl Source {
    fn of(url: &str) -> Self {
        match github_releases::watched(url) {
            Some((repository, collects)) => Self {
                label: repository.slug(),
                collects: Some(collects),
            },
            None => Self {
                label: feed_document::host(url).to_owned(),
                collects: None,
            },
        }
    }
}

#[derive(Serialize)]
struct FeedRow {
    id: i64,
    title: String,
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
        .order_by(Feed::title)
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
    source: Source,
    site_url: Option<String>,
    script: Option<String>,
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

pub async fn edit(feed: Feed) -> Page {
    let feed = EditedFeed {
        id: feed.id,
        source: Source::of(&feed.url),
        auth_kind: stored_kind(&feed),
        title: feed.title,
        site_url: feed.site_url,
        script: feed.script,
        is_paused: feed.paused_at.is_some(),
        last_fetched_at: feed.last_fetched_at,
        last_error: feed.last_error,
    };

    inertia::render("Feeds/Edit", props! { feed })
}

#[laravel::input]
#[validate(anyone)]
pub struct UpdateFeed {
    #[validate(required, max_length(255))]
    title: String,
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
