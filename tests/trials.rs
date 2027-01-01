use app::actions::feeds::{self, Refresh};
use app::models::{Entry, Feed};
use laravel::http::client;
use laravel::model::create;
use laravel::testing::prelude::*;

const PUBLISHED_RELEASES: &str = include_str!("fixtures/releases.json");

async fn refreshed(script: Option<&str>) -> laravel::Result<(Feed, Refresh)> {
    let mut feed = create!(Feed::factory() {
        url: "https://api.github.com/repos/laravel/rust/releases",
        title: "Laravel Rust",
        script: script.map(str::to_owned),
    })
    .await?;
    let _http = client::fake()
        .with("api.github.com/*", PUBLISHED_RELEASES)
        .prevent_stray_requests();
    let refresh = feeds::refresh(&mut feed).await?;

    Ok((feed, refresh))
}

#[laravel::test]
async fn a_script_is_tried_on_the_newest_entry_without_a_request(app: Application) -> laravel::Result<()> {
    let (feed, _) = refreshed(None).await?;
    let http = client::fake().prevent_stray_requests();
    let address = format!("/feeds/{}/script-trial", feed.id);

    app.post(&address)
        .json(json!({ "script": "entry.title = feed.title;", "expression": "feed.title.to_lower()" }))
        .await
        .assert_ok()
        .assert_json(json!({
            "expression": { "value": "laravel rust" },
            "completions": [],
            "outcome": { "kept": { "entry.title": "Laravel Rust" } },
        }));
    app.post(&address)
        .json(json!({ "script": "false", "expression": null }))
        .await
        .assert_json(json!({ "expression": null, "completions": [], "outcome": "discarded" }));

    http.assert_nothing_sent();
    app.assert_database_has("feeds", json!({ "id": feed.id, "script": null }))
        .await;

    Ok(())
}

#[laravel::test]
async fn the_edit_page_shows_what_a_script_reads(app: Application) -> laravel::Result<()> {
    let (feed, _) = refreshed(Some("false")).await?;

    app.get(format!("/feeds/{}/edit", feed.id))
        .await
        .assert_inertia()
        .equals(
            "feed.sample",
            json!({
                "entry.title": "v0.5.0",
                "entry.url": "https://github.com/laravel/rust/releases/tag/v0.5.0",
                "entry.author": "taylorotwell",
                "entry.content": "<h2>Fixed</h2><ul><li onclick=\"steal()\">Typed queries</li></ul><script>alert(1)</script>",
                "entry.categories": "[]",
                "entry.prerelease": "false",
                "entry.published_at": "2026-12-20T10:00:00Z",
                "feed.title": "Laravel Rust",
                "feed.url": "https://api.github.com/repos/laravel/rust/releases",
            }),
        );

    Ok(())
}

#[laravel::test]
async fn a_feed_whose_script_fails_still_has_an_entry_to_try_on(_app: Application) -> laravel::Result<()> {
    let (feed, refresh) = refreshed(Some("entry.missing.call()")).await?;

    assert!(matches!(refresh, Refresh::Failed(_)));
    assert_eq!(feed.sample_item().map(|item| item.title).as_deref(), Some("v0.5.0"));

    Ok(())
}

#[laravel::test]
async fn a_feed_never_read_has_nothing_to_try_on(app: Application) -> laravel::Result<()> {
    let feed = Feed::factory().create().await?;

    app.get(format!("/feeds/{}/edit", feed.id))
        .await
        .assert_inertia()
        .equals("feed.sample", json!(null));
    let response = app
        .post(format!("/feeds/{}/script-trial", feed.id))
        .json(json!({ "script": "true", "expression": null }))
        .await;
    response.assert_ok();

    Ok(())
}

#[laravel::test]
async fn a_feed_read_before_samples_were_kept_is_tried_on_its_newest_stored_entry(
    app: Application,
) -> laravel::Result<()> {
    let feed = Feed::factory().create().await?;
    create!(Entry::factory() { feed: &feed, title: "Older", published_at: laravel::now().minus(1.days()) }).await?;
    create!(Entry::factory() { feed: &feed, title: "Newest" }).await?;
    let http = client::fake().prevent_stray_requests();

    app.post(format!("/feeds/{}/script-trial", feed.id))
        .json(json!({ "script": "", "expression": "entry.title", "receiver": "entry.categories" }))
        .await
        .assert_ok()
        .assert_json(json!({ "expression": { "value": "Newest" } }));
    app.post(format!("/feeds/{}/script-trial", feed.id))
        .json(json!({ "script": "", "expression": "entry.prerelease", "receiver": null }))
        .await
        .assert_json(json!({ "expression": { "value": "known after the next refresh" } }));
    app.get(format!("/feeds/{}/edit", feed.id))
        .await
        .assert_inertia()
        .has("feed.sample")
        .missing("feed.sample.entry.prerelease");
    http.assert_nothing_sent();

    Ok(())
}
