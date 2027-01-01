use feed_rs::model::{Entry as ParsedEntry, Link};
use feed_rs::parser;
use laravel::http::client::{self, StreamedResponse, reqwest::Url};
use laravel::prelude::*;
use laravel::stream::TryStreamExt;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::support::feed_credentials::Credentials;
use crate::support::{github_issues, github_releases, public_address};

/// A busy repository's releases answer weighs several megabytes: every release lists all its assets.
pub const MAX_BODY_MEGABYTES: usize = 20;
const MAX_BODY_BYTES: usize = MAX_BODY_MEGABYTES * 1024 * 1024;
/// The request's own timeout restarts with every chunk, so a feed sent a few bytes at a time needs a limit on the whole.
const MAX_FETCH_TIME: std::time::Duration = std::time::Duration::from_secs(60);
const MAX_VALIDATOR_CHARACTERS: usize = 255;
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
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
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

/// What a server said identifies the version of the feed it served. Sent back with the
/// next request, it lets the server answer "nothing changed" instead of the whole feed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Validators {
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

#[derive(Debug)]
pub enum Fetched {
    /// The server still serves the version the validators name.
    Unchanged,
    Changed {
        document: FeedDocument,
        validators: Validators,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum FeedError {
    #[error("The address could not be reached.")]
    Unreachable,
    #[error("Internal and private addresses are not allowed.")]
    InternalAddress,
    #[error("The address answered with status {0}.")]
    Status(u16),
    #[error("The response is larger than {MAX_BODY_MEGABYTES} MB.")]
    TooLarge,
    #[error("The address does not serve an RSS, Atom or JSON feed.")]
    NotAFeed,
    #[error("GitHub's hourly request limit is used up. It works again within the hour.")]
    RateLimited,
    #[error("Credentials are only sent over https, so the feed address must start with https://.")]
    CredentialsOverHttp,
    #[error("The address redirects to another site, where the credentials are not sent.")]
    RedirectedElsewhere,
    #[error("The address asks for a sign-in. Add credentials to the feed.")]
    SignInNeeded,
    #[error("The address refused the credentials. Check them and enter them again.")]
    CredentialsRefused,
}

/// Whether the address may be requested at all: `http` or `https`, and not an internal IP address.
pub fn is_requestable(url: &str) -> bool {
    Url::parse(url).is_ok_and(|url| public_address::allows(&url))
}

pub async fn fetch(url: &str, credentials: Option<&Credentials>) -> Result<FeedDocument, FeedError> {
    match fetch_if_changed(url, &Validators::default(), credentials).await? {
        Fetched::Changed { document, .. } => Ok(document),
        Fetched::Unchanged => Err(FeedError::Status(304)),
    }
}

/// Fetches the feed unless the server says it is still the version `known` names.
pub async fn fetch_if_changed(
    url: &str,
    known: &Validators,
    credentials: Option<&Credentials>,
) -> Result<Fetched, FeedError> {
    match tokio::time::timeout(MAX_FETCH_TIME, request(url, known, credentials)).await {
        Ok(fetched) => fetched,
        Err(_) => {
            tracing::warn!(host = host(url), "feed request took too long");
            Err(FeedError::Unreachable)
        }
    }
}

async fn request(url: &str, known: &Validators, credentials: Option<&Credentials>) -> Result<Fetched, FeedError> {
    if !is_requestable(url) {
        tracing::warn!(host = host(url), "feed request refused: internal address");
        return Err(FeedError::InternalAddress);
    }
    if credentials.is_some() && Credentials::check_address(url).is_err() {
        tracing::warn!(host = host(url), "feed request refused: credentials over http");
        return Err(FeedError::CredentialsOverHttp);
    }

    let repository = github_releases::repository(url);
    let issue = github_issues::issue(url);
    let is_github_api = repository.is_some() || issue.is_some();

    let address = repository.map_or_else(|| url.to_owned(), |repository| repository.request_url());

    let mut request = client::get(&address)
        .configure_transport(if credentials.is_some() {
            public_address::guard_within_site
        } else {
            public_address::guard
        })
        .redact_url()
        .accept(if is_github_api {
            github_releases::ACCEPTED_TYPE
        } else {
            ACCEPTED_TYPES
        })
        .timeout(15.seconds());
    if let Some(etag) = &known.etag {
        request = request.header("if-none-match", etag);
    }
    if let Some(last_modified) = &known.last_modified {
        request = request.header("if-modified-since", last_modified);
    }

    request = match credentials {
        Some(Credentials::Basic { username, password }) => request.basic_auth(username, password),
        Some(Credentials::Bearer { token }) => request.token(token),
        Some(Credentials::Header { name, value }) => request.header(name, value),
        None => request,
    };

    let response = request.stream().await.map_err(|error| {
        if public_address::is_redirect_elsewhere(&error) {
            tracing::warn!(host = host(url), "feed request stopped: redirected to another site");
            return FeedError::RedirectedElsewhere;
        }
        if public_address::is_refusal(&error) {
            tracing::warn!(host = host(url), "feed request refused: internal address");
            return FeedError::InternalAddress;
        }

        tracing::warn!(host = host(url), %error, "feed request failed");
        FeedError::Unreachable
    })?;

    let status = response.status().as_u16();
    if status == 304 && *known != Validators::default() {
        tracing::info!(host = host(url), "feed did not change");
        return Ok(Fetched::Unchanged);
    }
    if !response.successful() {
        tracing::warn!(host = host(url), status, "feed request answered with an error");

        return Err(match status {
            401 if credentials.is_some() => FeedError::CredentialsRefused,
            401 => FeedError::SignInNeeded,
            403 | 429 if is_github_api => FeedError::RateLimited,
            403 if credentials.is_some() => FeedError::CredentialsRefused,
            _ => FeedError::Status(status),
        });
    }

    let validators = Validators {
        etag: validator(response.header("etag")),
        last_modified: validator(response.header("last-modified")),
    };

    let body = read_body(response, MAX_BODY_BYTES).await?;

    let document = match (repository, issue) {
        (Some(repository), _) => github_releases::parse(repository, &body),
        (_, Some(issue)) => github_issues::parse(issue, &body),
        (None, None) => parse(url, &body),
    }?;

    Ok(Fetched::Changed { document, validators })
}

/// Reads the answer to its end, giving up as soon as it is larger than `max_bytes`.
pub async fn read_body(response: StreamedResponse, max_bytes: usize) -> Result<Vec<u8>, FeedError> {
    let mut body = Vec::new();
    let mut chunks = response.chunks();
    while let Some(chunk) = chunks.try_next().await.map_err(|_| FeedError::Unreachable)? {
        if body.len() + chunk.len() > max_bytes {
            return Err(FeedError::TooLarge);
        }
        body.extend_from_slice(&chunk);
    }

    Ok(body)
}

fn validator(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty() && value.chars().count() <= MAX_VALIDATOR_CHARACTERS)
        .map(str::to_owned)
}

pub fn parse(url: &str, body: &[u8]) -> Result<FeedDocument, FeedError> {
    read(url, body, laravel::now().timestamp())
}

/// `fetched_at` dates the entries that carry no date of their own.
fn read(url: &str, body: &[u8], fetched_at: Timestamp) -> Result<FeedDocument, FeedError> {
    let feed = parser::Builder::new()
        .base_uri(Some(url))
        .build()
        .parse(body)
        .map_err(|error| {
            tracing::warn!(host = host(url), %error, "feed body could not be parsed");
            FeedError::NotAFeed
        })?;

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

/// Feed addresses can carry a private token in their path, query or credentials, so logs name the host only.
pub fn host(url: &str) -> &str {
    let without_scheme = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = without_scheme.split(['/', '?', '#']).next().unwrap_or_default();

    authority.rsplit_once('@').map_or(authority, |(_, host)| host)
}

pub fn truncate(value: &str, max_characters: usize) -> String {
    value.chars().take(max_characters).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEED_URL: &str = "https://example.com/feed.xml";

    fn noon() -> Timestamp {
        "2026-12-26T12:00:00Z".parse().unwrap()
    }

    fn read_at_noon(body: &[u8]) -> Result<FeedDocument, FeedError> {
        read(FEED_URL, body, noon())
    }

    fn rss(items: &str) -> String {
        format!(
            r#"<?xml version="1.0"?><rss version="2.0"><channel><title>Example</title>
            <link>https://example.com</link>{items}</channel></rss>"#
        )
    }

    #[test]
    fn host_names_only_the_host() {
        for (url, expected) in [
            ("https://example.com/feed?token=secret", "example.com"),
            ("https://example.com:8443/feed", "example.com:8443"),
            ("https://user:secret@example.com/feed", "example.com"),
            ("https://example.com#fragment", "example.com"),
            ("example.com/feed", "example.com"),
            ("", ""),
        ] {
            assert_eq!(host(url), expected, "{url}");
        }
    }

    #[test]
    fn truncate_counts_characters_not_bytes() {
        assert_eq!(truncate("città", 4), "citt");
        assert_eq!(truncate("città", 5), "città");
        assert_eq!(truncate("short", 100), "short");
    }

    #[test]
    fn only_public_http_addresses_are_requestable() {
        assert!(is_requestable("https://example.com/feed"));
        assert!(is_requestable("http://example.com/feed"));

        for url in [
            "ftp://example.com/feed",
            "file:///etc/passwd",
            "https://127.0.0.1/feed",
            "http://[::1]/feed",
            "http://192.168.1.1/feed",
            "not an address",
        ] {
            assert!(!is_requestable(url), "{url} should be refused");
        }
    }

    #[test]
    fn a_feed_is_read_into_items() {
        let body = rss(r#"<item><title> First </title><link>https://example.com/first</link>
            <guid>first</guid><pubDate>Sat, 19 Dec 2026 09:00:00 +0000</pubDate>
            <author>writer@example.com (Writer)</author><category>News</category>
            <description>Body</description></item>"#);

        let document = read_at_noon(body.as_bytes()).unwrap();
        let item = &document.items[0];

        assert_eq!(document.title.as_deref(), Some("Example"));
        assert_eq!(document.site_url.as_deref(), Some("https://example.com/"));
        assert_eq!(item.guid, "first");
        assert_eq!(item.title, "First");
        assert_eq!(item.url, "https://example.com/first");
        assert_eq!(item.content.as_deref(), Some("Body"));
        assert_eq!(item.categories, ["News"]);
        assert!(!item.prerelease);
        assert_eq!(item.published_at, "2026-12-19T09:00:00Z".parse().unwrap());
    }

    #[test]
    fn missing_fields_get_stand_ins() {
        let body = rss("<item><guid>bare</guid><description>   </description></item>");

        let document = read_at_noon(body.as_bytes()).unwrap();
        let item = &document.items[0];

        assert_eq!(item.title, "Untitled");
        assert_eq!(item.url, FEED_URL);
        assert_eq!(item.author, None);
        assert_eq!(item.published_at, noon());
        assert_eq!(item.content, None);
    }

    #[test]
    fn a_link_that_is_not_a_web_address_is_never_an_entry_url() {
        let body = rss("<item><guid>script</guid><title>Script</title><link>javascript:alert(1)</link></item>");

        let document = read_at_noon(body.as_bytes()).unwrap();

        assert_eq!(document.items[0].url, FEED_URL);
    }

    #[test]
    fn long_values_are_cut_to_what_the_database_holds() {
        let long_title = "t".repeat(MAX_TITLE_CHARACTERS + 50);
        let body = rss(&format!("<item><guid>long</guid><title>{long_title}</title></item>"));

        let document = read_at_noon(body.as_bytes()).unwrap();

        assert_eq!(document.items[0].title.chars().count(), MAX_TITLE_CHARACTERS);
    }

    #[test]
    fn only_the_first_items_are_read() {
        let items: String = (0..MAX_ITEMS + 5)
            .map(|number| format!("<item><guid>{number}</guid><title>Item {number}</title></item>"))
            .collect();

        let document = read_at_noon(rss(&items).as_bytes()).unwrap();

        assert_eq!(document.items.len(), MAX_ITEMS);
    }

    #[test]
    fn something_that_is_not_a_feed_is_refused() {
        let refused = read_at_noon(b"<html><body>Hello</body></html>");

        assert!(matches!(refused, Err(FeedError::NotAFeed)));
    }

    #[test]
    fn a_tag_an_atom_entry_writes_about_stays_text() {
        for element in ["summary", "content"] {
            let atom = format!(
                r#"<feed xmlns="http://www.w3.org/2005/Atom"><title>Example</title><id>feed</id>
                <updated>2026-12-26T12:00:00Z</updated><entry><id>1</id><title>Entry</title>
                <updated>2026-12-26T12:00:00Z</updated>
                <{element} type="html">Use &amp;lt;b&amp;gt;</{element}></entry></feed>"#
            );

            let document = read_at_noon(atom.as_bytes()).unwrap();

            assert_eq!(document.items[0].content.as_deref(), Some("Use &lt;b&gt;"), "{element}");
        }
    }

    #[test]
    fn a_feed_linking_to_itself_has_no_site() {
        let body = format!(
            r#"<?xml version="1.0"?><feed xmlns="http://www.w3.org/2005/Atom"><title> </title>
            <link href="{FEED_URL}"/><id>feed</id><updated>2026-12-19T09:00:00Z</updated></feed>"#
        );

        let document = read_at_noon(body.as_bytes()).unwrap();

        assert_eq!(document.title, None);
        assert_eq!(document.site_url, None);
        assert!(document.items.is_empty());
    }
}
