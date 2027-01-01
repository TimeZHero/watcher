use laravel::time::Timestamp;
use serde::Deserialize;

use crate::support::feed_document::{
    FeedDocument, FeedError, FeedItem, MAX_AUTHOR_CHARACTERS, MAX_TITLE_CHARACTERS, MAX_URL_CHARACTERS, truncate,
};
use crate::support::github_releases::{API_PREFIX, PAGE_PREFIX, Repository};

const OPENED: &str = "opened";
const REOPENED: &str = "reopened";

/// A GitHub issue or pull request: GitHub numbers them together and serves both as issues.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Issue<'url> {
    pub repository: Repository<'url>,
    pub number: u64,
}

impl Issue<'_> {
    pub fn api_url(&self) -> String {
        format!("{API_PREFIX}{}/issues/{}", self.repository.slug(), self.number)
    }

    pub fn slug(&self) -> String {
        format!("{}#{}", self.repository.slug(), self.number)
    }

    /// GitHub redirects it to the pull request when the number is one.
    fn page_url(&self) -> String {
        format!("{PAGE_PREFIX}{}/issues/{}", self.repository.slug(), self.number)
    }

    fn guid(&self, status: &str) -> String {
        format!("{}#{status}", self.api_url())
    }
}

/// The issue an API address belongs to, when the address is one.
pub fn issue(url: &str) -> Option<Issue<'_>> {
    let mut parts = url.strip_prefix(API_PREFIX)?.split('/');
    let (owner, name) = (parts.next()?, parts.next()?);
    let is_issue = parts.next()? == "issues";
    let number = parts.next()?.parse().ok()?;

    (is_issue && parts.next().is_none() && !owner.is_empty() && !name.is_empty()).then_some(Issue {
        repository: Repository { owner, name },
        number,
    })
}

#[derive(Deserialize)]
struct Answer {
    title: String,
    html_url: String,
    state: State,
    state_reason: Option<String>,
    body_html: Option<String>,
    user: Option<Account>,
    closed_by: Option<Account>,
    #[serde(default)]
    labels: Vec<Label>,
    pull_request: Option<PullRequest>,
    created_at: Timestamp,
    updated_at: Timestamp,
    closed_at: Option<Timestamp>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum State {
    Open,
    Closed,
}

#[derive(Deserialize)]
struct Account {
    login: String,
}

#[derive(Deserialize)]
struct Label {
    name: String,
}

#[derive(Deserialize)]
struct PullRequest {
    merged_at: Option<Timestamp>,
}

/// The issue as a feed whose only item is the status it has now, so each new status becomes a new entry.
pub fn parse(issue: Issue<'_>, body: &[u8]) -> Result<FeedDocument, FeedError> {
    let answer: Answer = serde_json::from_slice(body).map_err(|error| {
        tracing::warn!(%error, "github issue could not be parsed");
        FeedError::NotAFeed
    })?;

    let title = answer.title.trim();
    let page_url = Some(&answer.html_url)
        .filter(|url| url.starts_with(PAGE_PREFIX))
        .map_or_else(|| issue.page_url(), |url| truncate(url, MAX_URL_CHARACTERS));
    let is_merged = answer
        .pull_request
        .is_some_and(|pull_request| pull_request.merged_at.is_some());
    let reason = answer.state_reason.as_deref();

    let (guid, label, account, published_at) = match answer.state {
        State::Open if reason == Some(REOPENED) => (
            reopening(&issue.api_url(), answer.updated_at),
            "Reopened",
            None,
            answer.updated_at,
        ),
        State::Open => (issue.guid(OPENED), "Opened", answer.user, answer.created_at),
        State::Closed => {
            let closed_at = answer.closed_at.unwrap_or(answer.updated_at);
            let (status, label) = match reason {
                _ if is_merged => ("merged", "Merged"),
                Some("completed") => ("completed", "Closed as completed"),
                Some("not_planned") => ("not_planned", "Closed as not planned"),
                Some("duplicate") => ("duplicate", "Closed as duplicate"),
                _ => ("closed", "Closed"),
            };

            (
                issue.guid(&format!("{status}-{}", closed_at.as_second())),
                label,
                answer.closed_by,
                closed_at,
            )
        }
    };

    Ok(FeedDocument {
        title: Some(format!("#{} {title}", issue.number)),
        site_url: Some(page_url.clone()),
        items: vec![FeedItem {
            guid,
            title: truncate(&format!("{label}: {title}"), MAX_TITLE_CHARACTERS),
            url: page_url,
            author: account.map(|account| truncate(&account.login, MAX_AUTHOR_CHARACTERS)),
            content: answer.body_html.filter(|content| !content.trim().is_empty()),
            categories: answer.labels.into_iter().map(|label| label.name).collect(),
            prerelease: false,
            published_at,
        }],
    })
}

fn reopening(api_url: &str, seen_at: Timestamp) -> String {
    format!("{api_url}#{REOPENED}-{}", seen_at.as_second())
}

fn status(guid: &str) -> &str {
    let status = guid.rsplit_once('#').map_or(guid, |(_, status)| status);

    status.split_once('-').map_or(status, |(name, _)| name)
}

/// GitHub dates no reopening and does not even report one for a pull request, so an open issue
/// is compared with its newest stored entry: a reopening already stored stays that same entry
/// whatever else happens on the issue, and an issue stored as closed has been reopened.
pub fn follow(mut item: FeedItem, newest: Option<(&str, Timestamp)>, seen_at: Timestamp) -> FeedItem {
    let Some((newest_guid, newest_at)) = newest else {
        return item;
    };

    match (status(&item.guid), status(newest_guid)) {
        (OPENED | REOPENED, REOPENED) => {
            item.guid = newest_guid.to_owned();
            item.published_at = newest_at;
        }
        (OPENED, newest_status) if newest_status != OPENED => {
            let api_url = item.guid.split('#').next().unwrap_or_default();
            item.guid = reopening(api_url, seen_at);
            item.published_at = seen_at;
        }
        _ => return item,
    }
    if let Some(title) = item.title.strip_prefix("Opened: ") {
        item.title = truncate(&format!("Reopened: {title}"), MAX_TITLE_CHARACTERS);
        item.author = None;
    }

    item
}

#[cfg(test)]
mod tests {
    use super::*;

    const ISSUE: Issue<'static> = Issue {
        repository: Repository {
            owner: "acme",
            name: "app",
        },
        number: 7,
    };

    fn moment(value: &str) -> Timestamp {
        value.parse().expect("a valid timestamp")
    }

    fn served(changes: serde_json::Value) -> FeedItem {
        let mut answer = serde_json::json!({
            "title": "It breaks",
            "html_url": "https://github.com/acme/app/issues/7",
            "state": "open",
            "state_reason": null,
            "user": { "login": "reporter" },
            "closed_by": null,
            "labels": [{ "name": "bug" }],
            "created_at": "2026-12-01T10:00:00Z",
            "updated_at": "2026-12-20T10:00:00Z",
            "closed_at": null,
        });
        for (field, value) in changes.as_object().expect("an object") {
            answer[field] = value.clone();
        }

        parse(ISSUE, answer.to_string().as_bytes())
            .expect("the issue is read")
            .items
            .remove(0)
    }

    #[test]
    fn only_an_issue_api_address_names_an_issue() {
        assert_eq!(issue(&ISSUE.api_url()), Some(ISSUE));

        for url in [
            "https://github.com/acme/app/issues/7",
            "https://api.github.com/repos/acme/app/issues",
            "https://api.github.com/repos/acme/app/issues/seven",
            "https://api.github.com/repos/acme/app/issues/7/comments",
            "https://api.github.com/repos/acme/app/releases",
            "https://api.github.com/repos//app/issues/7",
        ] {
            assert_eq!(issue(url), None, "{url}");
        }
    }

    #[test]
    fn the_entry_is_the_status_the_issue_has_now() {
        let opened = served(serde_json::json!({}));
        assert_eq!(opened.title, "Opened: It breaks");
        assert_eq!(opened.author.as_deref(), Some("reporter"));
        assert_eq!(opened.categories, ["bug"]);
        assert_eq!(opened.published_at, moment("2026-12-01T10:00:00Z"));

        for (reason, merged_at, title) in [
            (Some("completed"), None, "Closed as completed: It breaks"),
            (Some("not_planned"), None, "Closed as not planned: It breaks"),
            (Some("duplicate"), None, "Closed as duplicate: It breaks"),
            (None, None, "Closed: It breaks"),
            (None, Some("2026-12-19T10:00:00Z"), "Merged: It breaks"),
        ] {
            let closed = served(serde_json::json!({
                "state": "closed",
                "state_reason": reason,
                "closed_at": "2026-12-19T10:00:00Z",
                "closed_by": { "login": "maintainer" },
                "pull_request": { "merged_at": merged_at },
            }));

            assert_eq!(closed.title, title);
            assert_eq!(closed.author.as_deref(), Some("maintainer"));
            assert_eq!(closed.published_at, moment("2026-12-19T10:00:00Z"));
        }
    }

    #[test]
    fn a_stored_reopening_stays_the_same_entry_when_the_issue_is_updated() {
        let first = served(serde_json::json!({ "state_reason": "reopened" }));
        let later = served(serde_json::json!({ "state_reason": "reopened", "updated_at": "2026-12-25T10:00:00Z" }));
        assert_ne!(first.guid, later.guid);

        let followed = follow(
            later,
            Some((&first.guid, first.published_at)),
            moment("2026-12-25T11:00:00Z"),
        );

        assert_eq!(followed, first);
    }

    #[test]
    fn an_open_pull_request_that_was_stored_closed_has_been_reopened() {
        let closed = served(serde_json::json!({ "state": "closed", "closed_at": "2026-12-19T10:00:00Z" }));
        let open = served(serde_json::json!({}));
        let seen_at = moment("2026-12-25T11:00:00Z");

        let reopened = follow(open.clone(), Some((&closed.guid, closed.published_at)), seen_at);
        assert_eq!(reopened.title, "Reopened: It breaks");
        assert_eq!(reopened.published_at, seen_at);

        let next = follow(
            open.clone(),
            Some((&reopened.guid, seen_at)),
            moment("2026-12-26T11:00:00Z"),
        );
        assert_eq!(next, reopened);

        assert_eq!(follow(open.clone(), None, seen_at), open);
        assert_eq!(
            follow(open.clone(), Some((&open.guid, open.published_at)), seen_at),
            open
        );
    }

    #[test]
    fn an_answer_that_is_not_an_issue_is_refused() {
        assert!(matches!(
            parse(ISSUE, br#"{"message":"Not Found"}"#),
            Err(FeedError::NotAFeed)
        ));
    }
}
