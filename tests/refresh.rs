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
