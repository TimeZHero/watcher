use feed_rs::model::{Entry as ParsedEntry, Link};
use feed_rs::parser;
use laravel::http::client::{self, reqwest::Url};
use laravel::prelude::*;
use laravel::stream::TryStreamExt;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::support::{github_releases, public_address};

const MAX_BODY_BYTES: usize = 5 * 1024 * 1024;
pub const MAX_ITEMS: usize = 200;
const ACCEPTED_TYPES: &str =
    "application/atom+xml, application/rss+xml, application/feed+json, application/xml;q=0.9, */*;q=0.5";

pub const MAX_TITLE_CHARACTERS: usize = 500;
pub const MAX_URL_CHARACTERS: usize = 2048;
pub const MAX_AUTHOR_CHARACTERS: usize = 255;

/// What a feed URL currently serves, in RSS, Atom or JSON Feed.
#[derive(Clone, Debug)]
pub struct FeedDocument {
    pub title: Option<String>,
    pub site_url: Option<String>,
    pub items: Vec<FeedItem>,
}

/// One entry as the feed publishes it, before the feed's script and sanitizing.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FeedItem {
    pub guid: String,
    pub title: String,
    pub url: String,
    pub author: Option<String>,
    pub content: Option<String>,
    pub categories: Vec<String>,
    /// Only a GitHub release says so about itself; always `false` for other feeds.
    pub prerelease: bool,
    pub published_at: Timestamp,
}

#[derive(Debug, thiserror::Error)]
pub enum FeedError {
    #[error("The address could not be reached.")]
    Unreachable,
    #[error("Internal and private addresses are not allowed.")]
    InternalAddress,
    #[error("The address answered with status {0}.")]
    Status(u16),
    #[error("The response is larger than 5 MB.")]
    TooLarge,
    #[error("The address does not serve an RSS, Atom or JSON feed.")]
    NotAFeed,
    #[error("GitHub's hourly request limit is used up. It works again within the hour.")]
    RateLimited,
}

/// Whether the address may be requested at all: `http` or `https`, and not an internal IP address.
pub fn is_requestable(url: &str) -> bool {
    Url::parse(url).is_ok_and(|url| public_address::allows(&url))
}

pub async fn fetch(url: &str) -> Result<FeedDocument, FeedError> {
    if !is_requestable(url) {
        tracing::warn!(host = host(url), "feed request refused: internal address");
        return Err(FeedError::InternalAddress);
    }

    let repository = github_releases::repository(url);

    let response = client::get(url)
        .configure_transport(public_address::guard)
        .redact_url()
        .accept(if repository.is_some() {
            github_releases::ACCEPTED_TYPE
        } else {
            ACCEPTED_TYPES
        })
        .timeout(15.seconds())
        .stream()
        .await
        .map_err(|error| {
            if public_address::is_refusal(&error) {
                tracing::warn!(host = host(url), "feed request refused: internal address");
                return FeedError::InternalAddress;
            }

            tracing::warn!(host = host(url), %error, "feed request failed");
            FeedError::Unreachable
        })?;

    if !response.successful() {
        let status = response.status().as_u16();
        tracing::warn!(host = host(url), status, "feed request answered with an error");

        return Err(match status {
            403 | 429 if repository.is_some() => FeedError::RateLimited,
            _ => FeedError::Status(status),
        });
    }

    let mut body = Vec::new();
    let mut chunks = response.chunks();
    while let Some(chunk) = chunks.try_next().await.map_err(|_| FeedError::Unreachable)? {
        if body.len() + chunk.len() > MAX_BODY_BYTES {
            return Err(FeedError::TooLarge);
        }
        body.extend_from_slice(&chunk);
    }

    match repository {
        Some(repository) => github_releases::parse(repository, &body),
        None => parse(url, &body),
    }
}

pub fn parse(url: &str, body: &[u8]) -> Result<FeedDocument, FeedError> {
    let feed = parser::Builder::new()
        .base_uri(Some(url))
        .build()
        .parse(body)
        .map_err(|error| {
            tracing::warn!(host = host(url), %error, "feed body could not be parsed");
            FeedError::NotAFeed
        })?;

    let fetched_at = laravel::now().timestamp();
    let items = feed
        .entries
        .into_iter()
        .take(MAX_ITEMS)
        .map(|entry| item(entry, url, fetched_at))
        .collect();

    Ok(FeedDocument {
        title: feed
            .title
            .map(|title| title.content)
            .filter(|title| !title.trim().is_empty()),
        site_url: page_link(&feed.links).filter(|link| link != url),
        items,
    })
}

fn item(entry: ParsedEntry, feed_url: &str, fetched_at: Timestamp) -> FeedItem {
    let url = page_link(&entry.links).unwrap_or_else(|| feed_url.to_owned());
    let published_at = entry
        .published
        .or(entry.updated)
        .and_then(|moment| Timestamp::from_second(moment.timestamp()).ok())
        .unwrap_or(fetched_at);

    FeedItem {
        guid: truncate(&entry.id, MAX_URL_CHARACTERS),
        title: entry
            .title
            .map(|title| title.content.trim().to_owned())
            .filter(|title| !title.is_empty())
            .map_or_else(|| "Untitled".to_owned(), |title| truncate(&title, MAX_TITLE_CHARACTERS)),
        url: truncate(&url, MAX_URL_CHARACTERS),
        author: entry
            .authors
            .into_iter()
            .map(|author| author.name.trim().to_owned())
            .find(|name| !name.is_empty())
            .map(|name| truncate(&name, MAX_AUTHOR_CHARACTERS)),
        content: entry
            .content
            .and_then(|content| content.body)
            .or(entry.summary.map(|summary| summary.content))
            .filter(|content| !content.trim().is_empty()),
        categories: entry.categories.into_iter().map(|category| category.term).collect(),
        prerelease: false,
        published_at,
    }
}

/// The link meant for people: `alternate` or untyped, never `self`, `enclosure` and the like.
fn page_link(links: &[Link]) -> Option<String> {
    links
        .iter()
        .find(|link| matches!(link.rel.as_deref(), None | Some("alternate")))
        .map(|link| link.href.clone())
        .filter(|href| href.starts_with("http://") || href.starts_with("https://"))
}

/// Feed addresses can carry a private token in their path or query, so logs name the host only.
pub fn host(url: &str) -> &str {
    let without_scheme = url.split_once("://").map_or(url, |(_, rest)| rest);

    without_scheme.split(['/', '?', '#']).next().unwrap_or_default()
}

pub fn truncate(value: &str, max_characters: usize) -> String {
    value.chars().take(max_characters).collect()
}
