use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::support::feed_document::{
    FeedDocument, FeedError, FeedItem, MAX_AUTHOR_CHARACTERS, MAX_ITEMS, MAX_TITLE_CHARACTERS, MAX_URL_CHARACTERS,
    truncate,
};

pub(super) const API_PREFIX: &str = "https://api.github.com/repos/";
const API_SUFFIX: &str = "/releases";

/// Asks for release notes as rendered HTML (`body_html`) instead of Markdown.
pub const ACCEPTED_TYPE: &str = "application/vnd.github.html+json";

/// As many as a feed keeps. GitHub answers with 30 by default, each listing all its assets,
/// which for some repositories is over 20 MB.
const RELEASES_PER_REQUEST: usize = 10;

pub(super) const PAGE_PREFIX: &str = "https://github.com/";
const TAG_FEED_SUFFIXES: [&str; 2] = ["/releases.atom", "/tags.atom"];

/// What a watched repository's feed lists: published releases only, or every tag.
#[derive(Clone, Copy, Debug, Default, Deserialize, Enum, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Collects {
    #[default]
    Releases,
    Tags,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Repository<'url> {
    pub owner: &'url str,
    pub name: &'url str,
}

impl Repository<'_> {
    pub fn api_url(&self) -> String {
        format!("{API_PREFIX}{}/{}{API_SUFFIX}", self.owner, self.name)
    }

    /// What is requested for `api_url`, which stays the feed's address.
    pub fn request_url(&self) -> String {
        format!("{}?per_page={RELEASES_PER_REQUEST}", self.api_url())
    }

    /// GitHub's own feed, which lists every tag whether or not it has a release.
    pub fn tags_url(&self) -> String {
        format!("{PAGE_PREFIX}{}/{}/releases.atom", self.owner, self.name)
    }

    pub fn feed_url(&self, collects: Collects) -> String {
        match collects {
            Collects::Releases => self.api_url(),
            Collects::Tags => self.tags_url(),
        }
    }

    pub fn slug(&self) -> String {
        format!("{}/{}", self.owner, self.name)
    }

    fn page_url(&self) -> String {
        format!("https://github.com/{}/{}/releases", self.owner, self.name)
    }
}

/// The repository a releases API address belongs to, when the address is one.
pub fn repository(url: &str) -> Option<Repository<'_>> {
    let (owner, name) = url
        .strip_prefix(API_PREFIX)?
        .strip_suffix(API_SUFFIX)?
        .split_once('/')?;

    (!owner.is_empty() && !name.is_empty() && !name.contains('/')).then_some(Repository { owner, name })
}

/// The repository a feed address watches and what it collects, when the address is one of GitHub's.
pub fn watched(url: &str) -> Option<(Repository<'_>, Collects)> {
    if let Some(repository) = repository(url) {
        return Some((repository, Collects::Releases));
    }

    let path = url.strip_prefix(PAGE_PREFIX)?;
    let (owner, name) = TAG_FEED_SUFFIXES
        .iter()
        .find_map(|suffix| path.strip_suffix(suffix))?
        .split_once('/')?;

    (!owner.is_empty() && !name.is_empty() && !name.contains('/'))
        .then_some((Repository { owner, name }, Collects::Tags))
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    name: Option<String>,
    html_url: String,
    body_html: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    published_at: Option<Timestamp>,
    author: Option<Author>,
}

#[derive(Deserialize)]
struct Author {
    login: String,
}

pub fn parse(repository: Repository<'_>, body: &[u8]) -> Result<FeedDocument, FeedError> {
    let releases: Vec<Release> = serde_json::from_slice(body).map_err(|error| {
        tracing::warn!(%error, "github releases could not be parsed");
        FeedError::NotAFeed
    })?;

    let items = releases
        .into_iter()
        .filter(|release| !release.draft && release.html_url.starts_with("https://"))
        .take(MAX_ITEMS)
        .map(item)
        .collect();

    Ok(FeedDocument {
        title: Some(format!("{}/{} releases", repository.owner, repository.name)),
        site_url: Some(repository.page_url()),
        items,
    })
}

fn item(release: Release) -> FeedItem {
    let title = release
        .name
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or(release.tag_name);
    let url = truncate(&release.html_url, MAX_URL_CHARACTERS);

    FeedItem {
        // The release page address is also what the tags feed links to, so entries
        // stored before a feed moved to the API keep their identity.
        guid: url.clone(),
        title: truncate(&title, MAX_TITLE_CHARACTERS),
        url,
        author: release
            .author
            .map(|author| truncate(&author.login, MAX_AUTHOR_CHARACTERS)),
        content: release.body_html.filter(|content| !content.trim().is_empty()),
        categories: Vec::new(),
        prerelease: release.prerelease,
        published_at: release.published_at.unwrap_or_else(|| laravel::now().timestamp()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_releases_api_address_names_a_repository() {
        assert_eq!(
            repository("https://api.github.com/repos/laravel/rust/releases"),
            Some(Repository {
                owner: "laravel",
                name: "rust"
            })
        );

        for url in [
            "https://github.com/laravel/rust/releases.atom",
            "https://api.github.com/repos/laravel/rust/tags",
            "https://api.github.com/repos/laravel/rust/extra/releases",
            "https://api.github.com/repos//rust/releases",
        ] {
            assert_eq!(repository(url), None, "{url}");
        }
    }

    #[test]
    fn an_answer_that_is_not_a_list_of_releases_is_refused() {
        let repository = Repository {
            owner: "laravel",
            name: "rust",
        };

        let refused = parse(repository, br#"{"message":"Not Found"}"#);

        assert!(matches!(refused, Err(FeedError::NotAFeed)));
    }

    #[test]
    fn a_github_address_tells_what_it_collects() {
        let repository = Repository {
            owner: "laravel",
            name: "rust",
        };

        for collects in [Collects::Releases, Collects::Tags] {
            assert_eq!(watched(&repository.feed_url(collects)), Some((repository, collects)));
        }
        assert_eq!(
            watched("https://github.com/laravel/rust/tags.atom"),
            Some((repository, Collects::Tags))
        );
        assert_eq!(watched("https://github.com/laravel/rust/commits.atom"), None);
        assert_eq!(watched("https://example.com/laravel/rust/releases.atom"), None);
    }

    #[test]
    fn drafts_are_left_out_and_prereleases_are_flagged() {
        let body = br#"[
            {"tag_name": "v2.0.0-rc.1", "name": "", "html_url": "https://github.com/acme/app/releases/tag/v2.0.0-rc.1",
             "body_html": "<p>Candidate</p>", "prerelease": true, "published_at": "2026-12-20T10:00:00Z",
             "author": {"login": "taylor"}},
            {"tag_name": "v2.0.0", "name": "Two", "html_url": "https://github.com/acme/app/releases/tag/v2.0.0",
             "draft": true, "published_at": null}
        ]"#;

        let document = parse(
            Repository {
                owner: "acme",
                name: "app",
            },
            body,
        )
        .unwrap();

        assert_eq!(document.title.as_deref(), Some("acme/app releases"));
        assert_eq!(document.items.len(), 1);
        assert_eq!(document.items[0].title, "v2.0.0-rc.1");
        assert_eq!(document.items[0].author.as_deref(), Some("taylor"));
        assert!(document.items[0].prerelease);
    }
}
