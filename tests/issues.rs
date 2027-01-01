use app::actions::feeds;
use app::models::{Entry, Feed};
use laravel::http::client;
use laravel::testing::prelude::*;
use serde_json::Value;

const ADDRESS: &str = "https://api.github.com/repos/acme/app/issues/7";

fn answer(state: &str, reason: Option<&str>, updated_at: &str, closed_at: Option<&str>) -> Value {
    json!({
        "title": "It breaks",
        "html_url": "https://github.com/acme/app/issues/7",
        "state": state,
        "state_reason": reason,
        "body_html": "<p>Steps</p><script>alert(1)</script>",
        "user": { "login": "reporter" },
        "closed_by": null,
        "labels": [{ "name": "bug" }],
        "created_at": "2026-12-01T10:00:00Z",
        "updated_at": updated_at,
        "closed_at": closed_at,
    })
}

async fn refresh_with(feed: &mut Feed, answer: Value) -> laravel::Result<Vec<String>> {
    let _http = client::fake().with(ADDRESS, answer).prevent_stray_requests();
    feeds::refresh(feed).await?;

    Entry::query()
        .order_by(Entry::published_at.asc())
        .pluck(Entry::title)
        .await
}

#[laravel::test]
async fn an_issue_is_watched_however_its_address_is_written(app: Application) -> laravel::Result<()> {
    let http = client::fake()
        .with(ADDRESS, answer("open", None, "2026-12-02T10:00:00Z", None))
        .prevent_stray_requests();

    for input in [
        "https://github.com/acme/app/issues/7",
        "https://github.com/acme/app/issues/7#issuecomment-1",
        "https://github.com/acme/app/pull/7/files?w=1",
        "acme/app#7",
    ] {
        app.post("/feeds")
            .form([("url", input)])
            .await
            .assert_redirect_to("/feeds");
    }

    http.assert_sent_count(1);
    app.assert_database_count("feeds", 1).await;
    app.assert_database_has(
        "feeds",
        json!({ "url": ADDRESS, "title": "#7 It breaks", "site_url": "https://github.com/acme/app/issues/7" }),
    )
    .await;
    app.assert_database_has(
        "entries",
        json!({ "title": "Opened: It breaks", "author": "reporter", "content": "<p>Steps</p>" }),
    )
    .await;
    app.get("/feeds")
        .await
        .assert_inertia()
        .equals("feeds.0.source.label", "acme/app#7")
        .equals("feeds.0.source.is_issue", true);

    Ok(())
}

#[laravel::test]
async fn only_a_change_of_status_adds_an_entry(app: Application) -> laravel::Result<()> {
    let mut feed = laravel::model::create!(Feed::factory() { url: ADDRESS }).await?;
    let opened = "Opened: It breaks";
    let closed = "Closed as completed: It breaks";
    let reopened = "Reopened: It breaks";

    refresh_with(&mut feed, answer("open", None, "2026-12-02T10:00:00Z", None)).await?;
    app.post("/reads").await;
    let commented = refresh_with(&mut feed, answer("open", None, "2026-12-03T10:00:00Z", None)).await?;
    assert_eq!(commented, [opened]);
    app.assert_database_missing("entries", json!({ "read_at": null })).await;

    let closing = || {
        answer(
            "closed",
            Some("completed"),
            "2026-12-04T10:00:00Z",
            Some("2026-12-04T10:00:00Z"),
        )
    };
    assert_eq!(refresh_with(&mut feed, closing()).await?, [opened, closed]);
    assert_eq!(refresh_with(&mut feed, closing()).await?, [opened, closed]);

    for updated_at in ["2026-12-05T10:00:00Z", "2026-12-06T10:00:00Z"] {
        assert_eq!(
            refresh_with(&mut feed, answer("open", Some("reopened"), updated_at, None)).await?,
            [opened, closed, reopened]
        );
    }

    let closed_again = answer(
        "closed",
        Some("completed"),
        "2026-12-07T10:00:00Z",
        Some("2026-12-07T10:00:00Z"),
    );
    assert_eq!(
        refresh_with(&mut feed, closed_again).await?,
        [opened, closed, reopened, closed]
    );

    Ok(())
}

#[laravel::test]
async fn a_used_up_github_limit_is_named(app: Application) {
    let _http = client::fake().with(ADDRESS, 403).prevent_stray_requests();

    app.post("/feeds")
        .from("/feeds")
        .form([("url", "acme/app#7")])
        .await
        .assert_redirect_back_with_errors(&["url"]);

    app.assert_database_empty("feeds").await;
}
