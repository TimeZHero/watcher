use app::actions::feeds::{self, Import, Watchlist, WatchlistFeed};
use app::models::Feed;
use laravel::http::client::{self, Attachment};
use laravel::model::create;
use laravel::testing::prelude::*;

const PUBLISHED_RELEASES: &str = include_str!("fixtures/releases.json");
const DISCARD_CANDIDATES: &str = r#"!entry.title.contains("-rc")"#;

fn listed(url: &str, title: &str, script: Option<&str>) -> WatchlistFeed {
    WatchlistFeed {
        url: url.to_owned(),
        title: Some(title.to_owned()),
        script: script.map(str::to_owned),
        paused: Some(false),
    }
}

#[laravel::test]
async fn the_export_downloads_every_feed_with_its_script(app: Application) -> laravel::Result<()> {
    create!(Feed::factory() {
        url: "https://github.com/laravel/rust/releases.atom",
        title: "Rust releases",
        script: Some(DISCARD_CANDIDATES.to_owned()),
    })
    .await?;

    app.get("/watchlist")
        .await
        .assert_ok()
        .assert_header("content-disposition", "attachment; filename=\"watcher-feeds.json\"");

    assert_eq!(
        feeds::export().await?,
        Watchlist {
            feeds: vec![listed(
                "https://github.com/laravel/rust/releases.atom",
                "Rust releases",
                Some(DISCARD_CANDIDATES)
            )]
        }
    );

    Ok(())
}

#[laravel::test]
async fn an_exported_file_is_imported(app: Application) -> laravel::Result<()> {
    let watched = create!(Feed::factory() { url: "https://feed.laravel-news.com/", title: "Old title" }).await?;
    let _http = client::fake()
        .with("api.github.com/*", PUBLISHED_RELEASES)
        .prevent_stray_requests();
    let file = serde_json::to_vec(&Watchlist {
        feeds: vec![
            listed("laravel/rust", "Rust releases", Some(DISCARD_CANDIDATES)),
            listed("https://feed.laravel-news.com/", "Laravel News", None),
            listed("http://127.0.0.1/feed.xml", "Internal", None),
            listed("https://example.com/feed.xml", "Broken script", Some("let = ;")),
        ],
    })?;

    app.post("/watchlist")
        .attach("watchlist", Attachment::from_data(file, "watcher-feeds.json"))
        .follow_redirects()
        .await
        .assert_inertia()
        .flash("notice.kind", "failure")
        .has_flash("notice.message");

    app.assert_database_count("feeds", 2).await;
    app.assert_database_has("feeds", json!({ "id": watched.id, "title": "Laravel News" }))
        .await;
    app.assert_database_has(
        "feeds",
        json!({ "url": "https://api.github.com/repos/laravel/rust/releases", "title": "Rust releases", "script": DISCARD_CANDIDATES }),
    )
    .await;
    app.assert_database_has("entries", json!({ "title": "v0.5.0" })).await;
    app.assert_database_missing("entries", json!({ "title": "v0.5.0-rc.1" }))
        .await;

    Ok(())
}

#[laravel::test]
async fn a_file_that_is_not_an_export_is_refused(app: Application) {
    app.post("/watchlist")
        .attach("watchlist", Attachment::from_data("not json", "watcher-feeds.json"))
        .await
        .assert_invalid(&["watchlist"]);

    app.assert_database_count("feeds", 0).await;
}

#[laravel::test]
async fn importing_twice_changes_nothing(_app: Application) -> laravel::Result<()> {
    let _http = client::fake()
        .with("api.github.com/*", PUBLISHED_RELEASES)
        .prevent_stray_requests();
    let watchlist = || Watchlist {
        feeds: vec![listed("laravel/rust", "Rust releases", Some(DISCARD_CANDIDATES))],
    };

    feeds::import(watchlist()).await?;

    assert_eq!(
        feeds::import(watchlist()).await?,
        Import {
            added: 0,
            updated: 1,
            skipped: Vec::new()
        }
    );
    assert_eq!(
        feeds::export().await?,
        Watchlist {
            feeds: vec![listed(
                "https://api.github.com/repos/laravel/rust/releases",
                "Rust releases",
                Some(DISCARD_CANDIDATES)
            )],
        }
    );

    Ok(())
}

#[laravel::test]
async fn a_paused_feed_is_imported_paused_and_without_a_request(app: Application) -> laravel::Result<()> {
    let _http = client::fake().prevent_stray_requests();

    let import = feeds::import(Watchlist {
        feeds: vec![WatchlistFeed {
            paused: Some(true),
            ..listed("https://feed.laravel-news.com/", "Laravel News", None)
        }],
    })
    .await?;

    assert_eq!(import.added, 1);
    let feed = Feed::query().first_or_fail().await?;
    assert!(feed.paused_at.is_some());
    assert_eq!(feeds::export().await?.feeds[0].paused, Some(true));
    app.assert_database_count("entries", 0).await;

    Ok(())
}
