use app::models::{Entry, Feed};
use laravel::http::client;
use laravel::model::create;
use laravel::testing::prelude::*;

const RELEASES: &str = include_str!("fixtures/releases.atom");
const PUBLISHED_RELEASES: &str = include_str!("fixtures/releases.json");
const NEWS: &str = include_str!("fixtures/news.rss");

#[laravel::test]
async fn a_github_repository_is_watched_through_its_published_releases(app: Application) -> laravel::Result<()> {
    let http = client::fake()
        .with(
            "api.github.com/repos/laravel/rust/releases?per_page=10",
            PUBLISHED_RELEASES,
        )
        .prevent_stray_requests();

    for input in ["laravel/rust", "https://github.com/laravel/rust/"] {
        app.post("/feeds")
            .form([("url", input)])
            .await
            .assert_redirect_to("/feeds");
    }

    app.assert_database_count("feeds", 1).await;
    app.assert_database_has(
        "feeds",
        json!({
            "url": "https://api.github.com/repos/laravel/rust/releases",
            "title": "laravel/rust releases",
            "site_url": "https://github.com/laravel/rust/releases",
        }),
    )
    .await;
    app.assert_database_has(
        "entries",
        json!({ "title": "v0.5.0", "url": "https://github.com/laravel/rust/releases/tag/v0.5.0", "author": "taylorotwell" }),
    )
    .await;
    app.assert_database_count("entries", 2).await;
    http.assert_sent_count(1);

    Ok(())
}

#[laravel::test]
async fn any_feed_address_can_be_watched(app: Application) -> laravel::Result<()> {
    let _http = client::fake()
        .with("feed.laravel-news.com", NEWS)
        .prevent_stray_requests();

    app.post("/feeds")
        .form([("url", "https://feed.laravel-news.com/")])
        .follow_redirects()
        .await
        .assert_inertia()
        .component("Feeds/Index")
        .flash("notice.kind", "success")
        .flash("notice.message", "Now watching Laravel News.");

    app.assert_database_has(
        "feeds",
        json!({ "title": "Laravel News", "site_url": "https://laravel-news.com/" }),
    )
    .await;
    app.assert_database_has(
        "entries",
        json!({ "title": "Building a watchlist", "author": "Yannick", "guid": "https://laravel-news.com/watchlist" }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn feed_content_is_sanitized_before_it_is_stored(app: Application) -> laravel::Result<()> {
    let _http = client::fake()
        .with("api.github.com/*", PUBLISHED_RELEASES)
        .prevent_stray_requests();

    app.post("/feeds").form([("url", "laravel/rust")]).await;

    let entry = Entry::query()
        .filter(Entry::title.eq("v0.5.0"))
        .first()
        .await?
        .expect("the entry is stored");
    let content = entry.content.expect("the entry has content");
    assert!(content.contains("<h2>Fixed</h2>"));
    assert!(!content.contains("script"));
    assert!(!content.contains("onclick"));

    Ok(())
}

#[laravel::test]
async fn addresses_that_are_not_feeds_are_refused(app: Application) -> laravel::Result<()> {
    for failure in [
        client::failed_connection(),
        404.into(),
        "<html><body>Not a feed</body></html>".into(),
    ] {
        let _http = client::fake().with("example.com/*", failure).prevent_stray_requests();

        app.post("/feeds")
            .from("/feeds")
            .form([("url", "https://example.com/feed.xml")])
            .await
            .assert_redirect_back_with_errors(&["url"]);
    }

    app.assert_database_empty("feeds").await;

    Ok(())
}

#[laravel::test]
async fn input_that_is_neither_a_url_nor_a_repository_is_refused_without_a_request(
    app: Application,
) -> laravel::Result<()> {
    let http = client::fake().prevent_stray_requests();

    for input in [
        "",
        "laravel",
        "ftp://example.com/feed.xml",
        "file:///etc/passwd",
        "owner/..",
        "a/b/c",
    ] {
        app.post("/feeds")
            .from("/feeds")
            .form([("url", input)])
            .await
            .assert_redirect_back_with_errors(&["url"]);
    }

    app.assert_database_empty("feeds").await;
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn the_feeds_page_lists_feeds_with_their_state(app: Application) -> laravel::Result<()> {
    let feed = create!(Feed::factory() {
        title: "Broken feed",
        script: "false".to_owned(),
        last_error: "The address could not be reached.".to_owned(),
    })
    .await?;
    create!(Entry::factory() { feed: &feed }).await?;

    app.get("/feeds")
        .await
        .assert_inertia()
        .component("Feeds/Index")
        .equals("feeds.0.title", "Broken feed")
        .equals("feeds.0.has_script", true)
        .equals("feeds.0.entries", 1)
        .equals("feeds.0.last_error", "The address could not be reached.");

    Ok(())
}

#[laravel::test]
async fn a_feed_can_be_renamed_and_given_a_script(app: Application) -> laravel::Result<()> {
    let feed = create!(Feed::factory() { url: "https://github.com/laravel/rust/releases.atom" }).await?;
    create!(Entry::factory() { feed: &feed, guid: "tag:github.com,2008:Repository/1/v0.5.0-rc.1" }).await?;
    let _http = client::fake().with("github.com/*", RELEASES).prevent_stray_requests();

    app.put(format!("/feeds/{}", feed.id))
        .form([
            ("title", "Laravel Rust"),
            ("script", r#"if entry.title.contains("-rc") { return false; }"#),
        ])
        .await
        .assert_redirect_to("/feeds");

    app.assert_database_has("feeds", json!({ "id": feed.id, "title": "Laravel Rust" }))
        .await;
    app.assert_database_has("entries", json!({ "feed_id": feed.id, "title": "v0.5.0" }))
        .await;
    app.assert_database_count("entries", 1).await;

    Ok(())
}

#[laravel::test]
async fn a_script_that_does_not_compile_is_refused(app: Application) -> laravel::Result<()> {
    let feed = Feed::factory().create().await?;
    let http = client::fake().prevent_stray_requests();

    app.put(format!("/feeds/{}", feed.id))
        .from(&format!("/feeds/{}/edit", feed.id))
        .form([("title", "Renamed"), ("script", "if entry.title {")])
        .await
        .assert_redirect_back_with_errors(&["script"]);

    app.assert_database_missing("feeds", json!({ "title": "Renamed" }))
        .await;
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn a_script_can_be_previewed_without_saving_it(app: Application) -> laravel::Result<()> {
    let feed = Feed::factory().create().await?;
    let _http = client::fake().with("*", NEWS).prevent_stray_requests();

    app.post(format!("/feeds/{}/script-preview", feed.id))
        .form([("script", r#"!entry.categories.contains("Sponsor")"#)])
        .follow_redirects()
        .await
        .assert_inertia()
        .component("Feeds/Edit")
        .flash("preview.kept", json!(["Building a watchlist"]))
        .flash("preview.discarded", json!(["Sponsored: a product"]));

    app.assert_database_has("feeds", json!({ "id": feed.id, "script": null }))
        .await;
    app.assert_database_empty("entries").await;

    Ok(())
}

#[laravel::test]
async fn previewing_a_failing_script_shows_the_error(app: Application) -> laravel::Result<()> {
    let feed = Feed::factory().create().await?;
    let _http = client::fake().with("*", NEWS).prevent_stray_requests();

    app.post(format!("/feeds/{}/script-preview", feed.id))
        .form([("script", "loop { }")])
        .follow_redirects()
        .await
        .assert_inertia()
        .has_flash("preview.error")
        .flash("preview.kept", json!([]));

    Ok(())
}

#[laravel::test]
async fn removing_a_feed_removes_its_entries(app: Application) -> laravel::Result<()> {
    let feed = Feed::factory().create().await?;
    create!(Entry::factory() { feed: &feed }).await?;
    let kept = Entry::factory().create().await?;

    app.delete(format!("/feeds/{}", feed.id))
        .await
        .assert_redirect_to("/feeds");

    app.assert_database_missing("feeds", json!({ "id": feed.id })).await;
    app.assert_database_count("entries", 1).await;
    app.assert_database_has("entries", json!({ "id": kept.id })).await;

    Ok(())
}

#[laravel::test]
async fn editing_an_unknown_feed_is_not_found(app: Application) -> laravel::Result<()> {
    app.get("/feeds/999999/edit").await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn internal_addresses_are_refused_without_a_request(app: Application) {
    let http = client::fake().prevent_stray_requests();

    for address in [
        "http://127.0.0.1:8000/feed.xml",
        "http://[::1]/feed.xml",
        "http://169.254.169.254/latest/meta-data",
        "https://192.168.1.10/feed",
    ] {
        app.post("/feeds")
            .form([("url", address)])
            .await
            .assert_invalid(&["url"]);
    }

    app.assert_database_count("feeds", 0).await;
    http.assert_sent_count(0);
}

#[laravel::test]
async fn the_reader_needs_no_sign_in(app: Application) {
    app.get("/").await.assert_ok();
    app.get("/feeds").await.assert_ok();
    app.get("/login").await.assert_not_found();
}

#[laravel::test]
async fn a_repository_tags_feed_can_still_be_watched_by_its_address(app: Application) {
    let _http = client::fake().with("github.com/*", RELEASES).prevent_stray_requests();

    app.post("/feeds")
        .form([("url", "https://github.com/laravel/rust/releases.atom")])
        .await
        .assert_redirect_to("/feeds");

    app.assert_database_has(
        "feeds",
        json!({ "url": "https://github.com/laravel/rust/releases.atom", "title": "Release notes from rust" }),
    )
    .await;
}

#[laravel::test]
async fn githubs_request_limit_is_explained(app: Application) {
    let _http = client::fake().with("api.github.com/*", 403).prevent_stray_requests();

    app.post("/feeds")
        .from("/feeds")
        .form([("url", "laravel/rust")])
        .await
        .assert_redirect_back_with_errors(&["url"]);

    app.assert_database_count("feeds", 0).await;
}

const RELEASES_API: &str = "https://api.github.com/repos/laravel/rust/releases";
const TAGS_FEED: &str = "https://github.com/laravel/rust/releases.atom";

#[laravel::test]
async fn a_repository_can_be_watched_through_its_tags(app: Application) {
    let _http = client::fake()
        .with("github.com/laravel/rust/releases.atom", RELEASES)
        .prevent_stray_requests();

    app.post("/feeds")
        .form([("url", "laravel/rust"), ("collects", "tags")])
        .await
        .assert_redirect_to("/feeds");

    app.assert_database_has("feeds", json!({ "url": TAGS_FEED })).await;
    app.get("/feeds")
        .await
        .assert_inertia()
        .equals("feeds.0.source.label", "laravel/rust")
        .equals("feeds.0.source.collects", "tags");
}

#[laravel::test]
async fn a_repository_without_releases_is_watched_through_its_tags(app: Application) {
    let http = client::fake()
        .with("api.github.com/repos/laravel/rust/releases?per_page=10", "[]")
        .with("github.com/laravel/rust/releases.atom", RELEASES)
        .prevent_stray_requests();

    app.post("/feeds")
        .form([("url", "laravel/rust")])
        .follow_redirects()
        .await
        .assert_inertia()
        .flash("notice.kind", "info");

    app.assert_database_count("feeds", 1).await;
    app.assert_database_has("feeds", json!({ "url": TAGS_FEED })).await;
    app.assert_database_count("entries", 2).await;
    http.assert_sent_count(2);
}

#[laravel::test]
async fn what_a_repository_collects_must_be_releases_or_tags(app: Application) {
    let _http = client::fake().prevent_stray_requests();

    app.post("/feeds")
        .from("/feeds")
        .form([("url", "laravel/rust"), ("collects", "commits")])
        .await
        .assert_redirect_back_with_errors(&["collects"]);
}

#[laravel::test]
async fn moving_a_repository_to_its_tags_keeps_what_was_read(app: Application) -> laravel::Result<()> {
    let feed = create!(Feed::factory() { url: RELEASES_API, title: "Laravel Rust" }).await?;
    let release_page = "https://github.com/laravel/rust/releases/tag/v0.5.0";
    create!(Entry::factory() { feed: &feed, guid: release_page, url: release_page, read_at: laravel::now() }).await?;
    create!(Entry::factory() { feed: &feed, title: "No longer listed" }).await?;
    let _http = client::fake()
        .with("github.com/laravel/rust/releases.atom", RELEASES)
        .prevent_stray_requests();

    app.put(format!("/feeds/{}", feed.id))
        .form([("title", "Laravel Rust"), ("collects", "tags")])
        .await
        .assert_redirect_to("/feeds");

    app.assert_database_has("feeds", json!({ "id": feed.id, "url": TAGS_FEED }))
        .await;
    app.assert_database_count("entries", 2).await;
    app.assert_database_missing("entries", json!({ "title": "No longer listed" }))
        .await;
    let read = Entry::query()
        .filter(Entry::guid.eq("tag:github.com,2008:Repository/1/v0.5.0"))
        .first_or_fail()
        .await?;
    assert!(read.read_at.is_some());

    Ok(())
}

#[laravel::test]
async fn a_repository_that_cannot_be_moved_keeps_its_address(app: Application) -> laravel::Result<()> {
    let feed = create!(Feed::factory() { url: TAGS_FEED }).await?;
    let plain = create!(Feed::factory() { title: "Plain feed" }).await?;
    let _http = client::fake().with("api.github.com/*", 500).prevent_stray_requests();

    for moved in [&feed, &plain] {
        app.put(format!("/feeds/{}", moved.id))
            .from(&format!("/feeds/{}/edit", moved.id))
            .form([("title", "Kept"), ("collects", "releases")])
            .await
            .assert_redirect_back_with_errors(&["collects"]);
    }

    app.assert_database_has("feeds", json!({ "id": feed.id, "url": TAGS_FEED }))
        .await;

    Ok(())
}

#[laravel::test]
async fn a_repository_without_releases_whose_tags_are_watched_is_not_added_twice(
    app: Application,
) -> laravel::Result<()> {
    create!(Feed::factory() { url: TAGS_FEED }).await?;
    let _http = client::fake()
        .with("api.github.com/repos/laravel/rust/releases?per_page=10", "[]")
        .prevent_stray_requests();

    app.post("/feeds")
        .form([("url", "laravel/rust")])
        .follow_redirects()
        .await
        .assert_inertia()
        .flash("notice.kind", "info")
        .flash("notice.message", "You're already watching that feed.");

    app.assert_database_count("feeds", 1).await;

    Ok(())
}

#[laravel::test]
async fn a_repository_without_releases_or_reachable_tags_is_refused(app: Application) {
    let _http = client::fake()
        .with("api.github.com/repos/laravel/rust/releases?per_page=10", "[]")
        .with("github.com/laravel/rust/releases.atom", 404)
        .prevent_stray_requests();

    app.post("/feeds")
        .form([("url", "laravel/rust")])
        .await
        .assert_invalid(&["url"]);

    app.assert_database_count("feeds", 0).await;
}

#[laravel::test]
async fn a_repository_is_not_moved_onto_a_feed_that_is_already_watched(app: Application) -> laravel::Result<()> {
    let releases = create!(Feed::factory() { url: RELEASES_API }).await?;
    create!(Feed::factory() { url: TAGS_FEED }).await?;
    let http = client::fake().prevent_stray_requests();

    app.put(format!("/feeds/{}", releases.id))
        .from(&format!("/feeds/{}/edit", releases.id))
        .form([("title", "Kept"), ("collects", "tags")])
        .await
        .assert_redirect_back_with_errors(&["collects"]);
    app.put(format!("/feeds/{}", releases.id))
        .form([("title", "Renamed"), ("collects", "releases")])
        .await
        .assert_redirect_to("/feeds");

    app.assert_database_has(
        "feeds",
        json!({ "id": releases.id, "url": RELEASES_API, "title": "Renamed" }),
    )
    .await;
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn the_demo_data_can_be_seeded_twice(app: Application) {
    app.seed(app::seeders::database).await;
    app.seed(app::seeders::database).await;

    app.assert_database_count("feeds", 9).await;
    app.assert_database_count("entries", 3).await;
    app.assert_database_has(
        "feeds",
        json!({ "title": "Unreachable feed", "last_error": "The address could not be reached." }),
    )
    .await;
    app.get("/").await.assert_ok();
    app.get("/feeds").await.assert_ok();
}

#[laravel::test]
async fn saving_a_script_and_a_move_together_fetches_the_feed_once(app: Application) -> laravel::Result<()> {
    let feed = create!(Feed::factory() { url: RELEASES_API, title: "Laravel Rust" }).await?;
    let http = client::fake()
        .with("github.com/laravel/rust/releases.atom", RELEASES)
        .prevent_stray_requests();

    app.put(format!("/feeds/{}", feed.id))
        .form([("title", "Laravel Rust"), ("collects", "tags"), ("script", "false")])
        .await
        .assert_redirect_to("/feeds");

    http.assert_sent_count(1);
    app.assert_database_has("feeds", json!({ "id": feed.id, "url": TAGS_FEED, "script": "false" }))
        .await;
    app.assert_database_count("entries", 0).await;

    Ok(())
}

#[laravel::test]
async fn a_script_that_does_not_compile_moves_nothing(app: Application) -> laravel::Result<()> {
    let feed = create!(Feed::factory() { url: RELEASES_API, title: "Laravel Rust" }).await?;
    let http = client::fake().prevent_stray_requests();

    app.put(format!("/feeds/{}", feed.id))
        .from(&format!("/feeds/{}/edit", feed.id))
        .form([("title", "Renamed"), ("collects", "tags"), ("script", "let = ;")])
        .await
        .assert_redirect_back_with_errors(&["script"]);

    http.assert_nothing_sent();
    app.assert_database_has(
        "feeds",
        json!({ "id": feed.id, "url": RELEASES_API, "title": "Laravel Rust" }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn feeds_are_listed_alphabetically_whatever_the_case(app: Application) -> laravel::Result<()> {
    for title in ["zebra notes", "Beta releases", "alpha news"] {
        create!(Feed::factory() { title }).await?;
    }

    for page in ["/feeds", "/"] {
        app.get(page)
            .await
            .assert_inertia()
            .equals("feeds.0.title", "alpha news")
            .equals("feeds.1.title", "Beta releases")
            .equals("feeds.2.title", "zebra notes");
    }

    Ok(())
}
