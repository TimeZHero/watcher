use app::actions::feeds::{self, Refresh};
use app::models::{Entry, Feed};
use laravel::http::client;
use laravel::model::create;
use laravel::testing::prelude::*;

const RELEASES: &str = include_str!("fixtures/releases.atom");
const NEWS: &str = include_str!("fixtures/news.rss");

async fn releases_feed(script: Option<&str>) -> laravel::Result<Feed> {
    create!(Feed::factory() {
        url: "https://github.com/laravel/rust/releases.atom",
        script: script.map(str::to_owned),
    })
    .await
}

#[laravel::test]
async fn refreshing_stores_new_entries_once(app: Application) -> laravel::Result<()> {
    let mut feed = releases_feed(None).await?;
    let _http = client::fake().with("github.com/*", RELEASES).prevent_stray_requests();

    assert_eq!(
        feeds::refresh(&mut feed).await?,
        Refresh::Completed { kept: 2, discarded: 0 }
    );
    assert_eq!(
        feeds::refresh(&mut feed).await?,
        Refresh::Completed { kept: 2, discarded: 0 }
    );

    app.assert_database_count("entries", 2).await;
    assert!(feed.last_fetched_at.is_some());
    assert_eq!(feed.last_error, None);

    Ok(())
}

#[laravel::test]
async fn refreshing_keeps_the_read_state(app: Application) -> laravel::Result<()> {
    let mut feed = releases_feed(None).await?;
    let read = create!(Entry::factory().read() {
        feed: &feed,
        guid: "tag:github.com,2008:Repository/1/v0.5.0",
        title: "Old title",
    })
    .await?;
    let _http = client::fake().with("github.com/*", RELEASES).prevent_stray_requests();

    feeds::refresh(&mut feed).await?;

    let refreshed = Entry::find_or_fail(read.id).await?;
    assert_eq!(refreshed.title, "v0.5.0");
    assert!(refreshed.read_at.is_some());
    app.assert_database_count("entries", 2).await;

    Ok(())
}

#[laravel::test]
async fn the_script_discards_and_rewrites_entries(app: Application) -> laravel::Result<()> {
    let mut feed = releases_feed(Some(
        r#"if entry.title.contains("-rc") { return false; } entry.title = `Rust ${entry.title}`;"#,
    ))
    .await?;
    create!(Entry::factory() { feed: &feed, guid: "tag:github.com,2008:Repository/1/v0.5.0-rc.1" }).await?;
    let _http = client::fake().with("github.com/*", RELEASES).prevent_stray_requests();

    assert_eq!(
        feeds::refresh(&mut feed).await?,
        Refresh::Completed { kept: 1, discarded: 1 }
    );

    app.assert_database_count("entries", 1).await;
    app.assert_database_has("entries", json!({ "title": "Rust v0.5.0" }))
        .await;

    Ok(())
}

#[laravel::test]
async fn a_failing_script_keeps_the_entries_and_records_the_error(app: Application) -> laravel::Result<()> {
    let mut feed = releases_feed(Some("entry.missing.call()")).await?;
    create!(Entry::factory() { feed: &feed }).await?;
    let _http = client::fake().with("github.com/*", RELEASES).prevent_stray_requests();

    assert!(matches!(feeds::refresh(&mut feed).await?, Refresh::Failed(_)));

    app.assert_database_count("entries", 1).await;
    assert!(
        feed.last_error
            .expect("the error is recorded")
            .contains("The script failed on")
    );

    Ok(())
}

#[laravel::test]
async fn an_unreachable_feed_records_the_error_and_recovers(app: Application) -> laravel::Result<()> {
    let mut feed = releases_feed(None).await?;

    {
        let _http = client::fake().with("github.com/*", 503).prevent_stray_requests();
        assert_eq!(
            feeds::refresh(&mut feed).await?,
            Refresh::Failed("The address answered with status 503.".to_owned())
        );
    }
    app.assert_database_has(
        "feeds",
        json!({ "id": feed.id, "last_error": "The address answered with status 503." }),
    )
    .await;

    let _http = client::fake().with("github.com/*", RELEASES).prevent_stray_requests();
    feeds::refresh(&mut feed).await?;
    app.assert_database_has("feeds", json!({ "id": feed.id, "last_error": null }))
        .await;

    Ok(())
}

#[laravel::test]
async fn every_feed_is_refreshed_even_when_one_fails(app: Application) -> laravel::Result<()> {
    releases_feed(None).await?;
    create!(Feed::factory() { url: "https://feed.laravel-news.com/" }).await?;
    create!(Feed::factory() { url: "https://broken.example.com/feed.xml" }).await?;
    let http = client::fake()
        .with("github.com/*", RELEASES)
        .with("feed.laravel-news.com", NEWS)
        .with("broken.example.com/*", client::failed_connection())
        .prevent_stray_requests();

    feeds::refresh_all().await?;

    app.assert_database_count("entries", 4).await;
    app.assert_database_has(
        "feeds",
        json!({ "url": "https://broken.example.com/feed.xml", "last_error": "The address could not be reached." }),
    )
    .await;
    http.assert_sent_count(3);

    Ok(())
}

#[laravel::test]
async fn one_feed_can_be_refreshed_from_the_page(app: Application) -> laravel::Result<()> {
    let feed = releases_feed(None).await?;
    let other = create!(Feed::factory() { url: "https://feed.laravel-news.com/" }).await?;
    let http = client::fake().with("github.com/*", RELEASES).prevent_stray_requests();

    app.post("/refreshes")
        .from("/feeds")
        .form([("feed", feed.id.to_string())])
        .follow_redirects()
        .await
        .assert_inertia()
        .component("Feeds/Index")
        .flash("notice.kind", "success")
        .flash(
            "notice.message",
            format!("Refreshed {}: 2 kept, 0 discarded.", feed.title),
        );

    app.assert_database_missing("entries", json!({ "feed_id": other.id }))
        .await;
    http.assert_sent_count(1);

    Ok(())
}

#[laravel::test]
async fn the_refresh_command_fetches_every_feed(app: Application) -> laravel::Result<()> {
    releases_feed(None).await?;
    let _http = client::fake().with("github.com/*", RELEASES).prevent_stray_requests();

    app.command("feeds:refresh").await.assert_successful();

    app.assert_database_count("entries", 2).await;

    Ok(())
}

#[laravel::test]
async fn refreshing_keeps_only_the_newest_entries_of_the_feed(app: Application) -> laravel::Result<()> {
    let mut feed = releases_feed(None).await?;
    for days_old in 1..=12 {
        create!(Entry::factory() {
            feed: &feed,
            title: format!("Stored {days_old}"),
            published_at: "2026-12-17T10:00:00Z".parse::<laravel::time::Timestamp>()?.minus((days_old * 24).hours()),
        })
        .await?;
    }
    let other = create!(Feed::factory() { url: "https://other.example.com/feed.xml" }).await?;
    for _ in 0..12 {
        create!(Entry::factory() { feed: &other }).await?;
    }
    let _http = client::fake().with("github.com/*", RELEASES).prevent_stray_requests();

    feeds::refresh(&mut feed).await?;

    assert_eq!(Entry::query().filter(Entry::feed_id.eq(feed.id)).count().await?, 10);
    for kept in ["v0.5.0", "v0.5.0-rc.1", "Stored 1", "Stored 8"] {
        app.assert_database_has("entries", json!({ "title": kept })).await;
    }
    app.assert_database_missing("entries", json!({ "title": "Stored 9" }))
        .await;
    assert_eq!(Entry::query().filter(Entry::feed_id.eq(other.id)).count().await?, 12);

    Ok(())
}

#[laravel::test]
async fn only_feeds_that_went_six_hours_without_a_refresh_are_due(_app: Application) -> laravel::Result<()> {
    let never = create!(Feed::factory() { url: "https://never.example.com/feed.xml" }).await?;
    let stale = create!(Feed::factory() {
        url: "https://stale.example.com/feed.xml",
        last_fetched_at: laravel::now().minus(7.hours()),
    })
    .await?;
    let fresh = create!(Feed::factory() {
        url: "https://fresh.example.com/feed.xml",
        last_fetched_at: laravel::now().minus(5.hours()),
    })
    .await?;
    let http = client::fake().with("*", NEWS).prevent_stray_requests();

    feeds::refresh_due().await?;

    http.assert_sent_count(2);
    for (feed, entries) in [(never, 2), (stale, 2), (fresh, 0)] {
        assert_eq!(
            Entry::query().filter(Entry::feed_id.eq(feed.id)).count().await?,
            entries
        );
    }

    Ok(())
}

#[laravel::test]
async fn a_paused_feed_is_left_alone_until_it_is_resumed(app: Application) -> laravel::Result<()> {
    let feed = create!(Feed::factory() { url: "https://feed.laravel-news.com/" }).await?;
    let http = client::fake().with("*", NEWS).prevent_stray_requests();

    app.post(format!("/feeds/{}/pause", feed.id))
        .from("/feeds")
        .await
        .assert_redirect_to("/feeds");
    feeds::refresh_due().await?;
    feeds::refresh_all().await?;

    http.assert_nothing_sent();
    app.get("/feeds")
        .await
        .assert_inertia()
        .equals("feeds.0.is_paused", true);

    app.delete(format!("/feeds/{}/pause", feed.id))
        .from("/feeds")
        .await
        .assert_redirect_to("/feeds");

    http.assert_sent_count(1);
    app.assert_database_has("feeds", json!({ "id": feed.id, "paused_at": null }))
        .await;
    app.assert_database_count("entries", 2).await;

    Ok(())
}

#[laravel::test]
async fn every_feed_can_be_refreshed_from_the_page(app: Application) -> laravel::Result<()> {
    releases_feed(None).await?;
    let http = client::fake().with("github.com/*", RELEASES).prevent_stray_requests();

    app.post("/refreshes")
        .from("/feeds")
        .follow_redirects()
        .await
        .assert_inertia()
        .component("Feeds/Index")
        .flash("notice.kind", "success")
        .flash("notice.message", "Refreshed every feed that is not paused.");

    app.assert_database_count("entries", 2).await;
    http.assert_sent_count(1);

    Ok(())
}

#[laravel::test]
async fn a_refresh_that_fails_says_why(app: Application) -> laravel::Result<()> {
    let feed = releases_feed(None).await?;
    let _http = client::fake().with("github.com/*", 503).prevent_stray_requests();

    app.post("/refreshes")
        .from("/feeds")
        .form([("feed", feed.id.to_string())])
        .follow_redirects()
        .await
        .assert_inertia()
        .flash("notice.kind", "failure")
        .flash(
            "notice.message",
            format!("{}: The address answered with status 503.", feed.title),
        );

    Ok(())
}

#[laravel::test]
async fn resuming_a_feed_that_cannot_be_fetched_says_why(app: Application) -> laravel::Result<()> {
    let mut feed = releases_feed(None).await?;
    feeds::pause(&mut feed).await?;
    let _http = client::fake().with("github.com/*", 503).prevent_stray_requests();

    app.delete(format!("/feeds/{}/pause", feed.id))
        .from("/feeds")
        .follow_redirects()
        .await
        .assert_inertia()
        .flash("notice.kind", "failure")
        .flash(
            "notice.message",
            format!("Resumed {}, but: The address answered with status 503.", feed.title),
        );

    app.assert_database_has("feeds", json!({ "id": feed.id, "paused_at": null }))
        .await;

    Ok(())
}

#[laravel::test]
async fn a_feed_that_answers_too_much_is_refused(_app: Application) -> laravel::Result<()> {
    let mut feed = releases_feed(None).await?;
    let oversized = "x".repeat(20 * 1024 * 1024 + 1);
    let _http = client::fake().with("github.com/*", oversized).prevent_stray_requests();

    assert_eq!(
        feeds::refresh(&mut feed).await?,
        Refresh::Failed("The response is larger than 20 MB.".to_owned())
    );

    Ok(())
}

#[laravel::test]
async fn installing_needs_a_released_binary(app: Application) {
    for command in ["install", "uninstall"] {
        app.command(command)
            .await
            .assert_failed()
            .assert_error_output_contains("This only works with a released binary on macOS.");
    }
}

const FIRST_VERSION: &str = "\"v1\"";
const SERVED_ON: &str = "Sat, 19 Dec 2026 09:00:00 GMT";

fn versioned(body: &'static str) -> client::FakeResponse {
    client::response()
        .header("etag", FIRST_VERSION)
        .header("last-modified", SERVED_ON)
        .body(body)
}

#[laravel::test]
async fn a_feed_that_did_not_change_is_not_read_again(app: Application) -> laravel::Result<()> {
    let mut feed = releases_feed(None).await?;
    let http = client::fake()
        .with("github.com/*", client::sequence().push(versioned(RELEASES)).push(304))
        .prevent_stray_requests();

    assert_eq!(
        feeds::refresh(&mut feed).await?,
        Refresh::Completed { kept: 2, discarded: 0 }
    );
    app.assert_database_has(
        "feeds",
        json!({ "id": feed.id, "etag": FIRST_VERSION, "last_modified": SERVED_ON }),
    )
    .await;

    assert_eq!(feeds::refresh(&mut feed).await?, Refresh::Unchanged);

    http.assert_sent(|request| {
        request.has_header("if-none-match", FIRST_VERSION) && request.has_header("if-modified-since", SERVED_ON)
    });
    app.assert_database_count("entries", 2).await;
    app.assert_database_has("feeds", json!({ "id": feed.id, "last_error": null }))
        .await;

    Ok(())
}

#[laravel::test]
async fn an_unchanged_feed_says_so_on_the_page(app: Application) -> laravel::Result<()> {
    let feed = create!(Feed::factory() {
        url: "https://github.com/laravel/rust/releases.atom",
        etag: Some(FIRST_VERSION.to_owned()),
    })
    .await?;
    let _http = client::fake().with("github.com/*", 304).prevent_stray_requests();

    app.post("/refreshes")
        .from("/feeds")
        .form([("feed", feed.id.to_string())])
        .follow_redirects()
        .await
        .assert_inertia()
        .flash("notice.kind", "success")
        .flash("notice.message", format!("Refreshed {}: nothing new.", feed.title));

    Ok(())
}

#[laravel::test]
async fn a_changed_script_reads_the_feed_again_even_when_it_did_not_change(app: Application) -> laravel::Result<()> {
    let mut feed = releases_feed(None).await?;
    let http = client::fake()
        .with("github.com/*", versioned(RELEASES))
        .prevent_stray_requests();
    feeds::refresh(&mut feed).await?;

    let changes = feeds::FeedChanges {
        script: Some("false".to_owned()),
        ..feeds::FeedChanges::default()
    };
    let edited = feeds::edit(&mut feed, changes).await?;

    assert_eq!(edited.unwrap(), Some(Refresh::Completed { kept: 0, discarded: 2 }));
    http.assert_not_sent(|request| request.header("if-none-match").is_some());
    http.assert_sent_count(2);
    app.assert_database_count("entries", 0).await;

    Ok(())
}

#[laravel::test]
async fn a_feed_whose_script_failed_is_read_again_next_time(app: Application) -> laravel::Result<()> {
    let mut feed = releases_feed(Some("entry.missing.field")).await?;
    let http = client::fake()
        .with("github.com/*", versioned(RELEASES))
        .prevent_stray_requests();

    assert!(matches!(feeds::refresh(&mut feed).await?, Refresh::Failed(_)));
    assert!(matches!(feeds::refresh(&mut feed).await?, Refresh::Failed(_)));

    app.assert_database_has("feeds", json!({ "id": feed.id, "etag": null }))
        .await;
    http.assert_not_sent(|request| request.header("if-none-match").is_some());

    Ok(())
}

#[laravel::test]
async fn not_modified_is_an_error_when_nothing_was_stored(_app: Application) -> laravel::Result<()> {
    let mut feed = releases_feed(None).await?;
    let _http = client::fake().with("github.com/*", 304).prevent_stray_requests();

    assert_eq!(
        feeds::refresh(&mut feed).await?,
        Refresh::Failed("The address answered with status 304.".to_owned())
    );

    Ok(())
}

#[laravel::test]
async fn a_new_feed_that_answers_not_modified_is_not_watched(app: Application) {
    let _http = client::fake().with("*", 304).prevent_stray_requests();

    app.post("/feeds")
        .form([("url", "https://example.com/feed.xml")])
        .await
        .assert_invalid(&["url"]);

    app.assert_database_count("feeds", 0).await;
}

const UNREACHABLE: &str = "The address could not be reached.";

fn offline() -> client::HttpFake {
    client::fake()
        .with("*", client::failed_connection())
        .prevent_stray_requests()
}

#[laravel::test]
async fn a_feed_the_clock_could_not_reach_is_tried_again_without_a_warning(app: Application) -> laravel::Result<()> {
    let feed = releases_feed(None).await?;

    {
        let http = offline();
        feeds::refresh_due().await?;
        feeds::refresh_due().await?;
        http.assert_sent_count(2);
    }
    app.assert_database_has("feeds", json!({ "id": feed.id, "last_error": null }))
        .await;
    assert!(Feed::find_or_fail(feed.id).await?.unreachable_since.is_some());

    let _http = client::fake().with("github.com/*", RELEASES).prevent_stray_requests();
    feeds::refresh_due().await?;

    app.assert_database_has(
        "feeds",
        json!({ "id": feed.id, "last_error": null, "unreachable_since": null }),
    )
    .await;
    app.assert_database_count("entries", 2).await;

    Ok(())
}

#[laravel::test]
async fn a_feed_unreachable_for_an_hour_shows_why_and_is_tried_less_often(app: Application) -> laravel::Result<()> {
    let waiting = create!(Feed::factory() {
        url: "https://waiting.example.com/feed.xml",
        unreachable_since: laravel::now().minus(2.hours()),
        last_fetched_at: laravel::now().minus(4.minutes()),
    })
    .await?;
    let retried = create!(Feed::factory() {
        url: "https://retried.example.com/feed.xml",
        unreachable_since: laravel::now().minus(2.hours()),
        last_fetched_at: laravel::now().minus(6.minutes()),
    })
    .await?;
    let http = offline();

    feeds::refresh_due().await?;

    http.assert_sent_count(1);
    app.assert_database_has("feeds", json!({ "id": waiting.id, "last_error": null }))
        .await;
    app.assert_database_has("feeds", json!({ "id": retried.id, "last_error": UNREACHABLE }))
        .await;

    Ok(())
}

#[laravel::test]
async fn a_refresh_the_owner_asked_for_says_at_once_that_the_feed_is_unreachable(
    app: Application,
) -> laravel::Result<()> {
    let mut feed = releases_feed(None).await?;

    {
        let _http = offline();
        assert_eq!(
            feeds::refresh(&mut feed).await?,
            Refresh::Failed(UNREACHABLE.to_owned())
        );
    }
    app.assert_database_has("feeds", json!({ "id": feed.id, "last_error": UNREACHABLE }))
        .await;

    let _http = client::fake().with("github.com/*", RELEASES).prevent_stray_requests();
    feeds::refresh_due().await?;

    app.assert_database_has(
        "feeds",
        json!({ "id": feed.id, "last_error": null, "unreachable_since": null }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn a_failure_the_server_answered_with_waits_for_the_next_refresh(_app: Application) -> laravel::Result<()> {
    let mut feed = releases_feed(None).await?;
    let http = client::fake().with("github.com/*", 503).prevent_stray_requests();

    feeds::refresh(&mut feed).await?;
    feeds::refresh_due().await?;

    http.assert_sent_count(1);
    assert_eq!(feed.unreachable_since, None);

    Ok(())
}
