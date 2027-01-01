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
        folder: Some(String::new()),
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

#[laravel::test]
async fn a_file_listing_too_many_feeds_is_refused(app: Application) {
    let feeds: Vec<WatchlistFeed> = (0..=feeds::MAX_WATCHLIST_FEEDS)
        .map(|number| listed(&format!("https://example.com/{number}.xml"), "Example", None))
        .collect();
    let file = serde_json::to_vec(&Watchlist { feeds }).unwrap();

    app.post("/watchlist")
        .attach("watchlist", Attachment::from_data(file, "watcher-feeds.json"))
        .await
        .assert_invalid(&["watchlist"]);

    app.assert_database_count("feeds", 0).await;
}

#[laravel::test]
async fn importing_moves_watched_feeds_to_the_files_pause_state(app: Application) -> laravel::Result<()> {
    let running = create!(Feed::factory() { url: "https://running.example.com/feed.xml" }).await?;
    let mut stopped = create!(Feed::factory() { url: "https://stopped.example.com/feed.xml" }).await?;
    feeds::pause(&mut stopped).await?;
    let http = client::fake()
        .with("*", include_str!("fixtures/news.rss"))
        .prevent_stray_requests();

    let import = feeds::import(Watchlist {
        feeds: vec![
            WatchlistFeed {
                paused: Some(true),
                ..listed(&running.url, "Running", None)
            },
            WatchlistFeed {
                paused: Some(false),
                ..listed(&stopped.url, "Stopped", None)
            },
        ],
    })
    .await?;

    assert_eq!(import.updated, 2);
    assert!(Feed::find_or_fail(running.id).await?.paused_at.is_some());
    app.assert_database_has("feeds", json!({ "id": stopped.id, "paused_at": null }))
        .await;
    http.assert_sent_count(1);

    Ok(())
}

#[laravel::test]
async fn feeds_that_cannot_be_imported_are_skipped_with_the_reason(app: Application) -> laravel::Result<()> {
    let _http = client::fake().prevent_stray_requests();
    let too_long = "x".repeat(app::support::feed_script::MAX_SCRIPT_CHARACTERS + 1);

    let import = feeds::import(Watchlist {
        feeds: vec![
            listed("https://example.com/long.xml", "Long", Some(&too_long)),
            listed("https://example.com/broken.xml", "Broken", Some("let = ;")),
            WatchlistFeed {
                url: "http://127.0.0.1/feed.xml".to_owned(),
                title: None,
                script: None,
                folder: None,
                paused: None,
            },
        ],
    })
    .await?;

    assert_eq!(import.added, 0);
    assert_eq!(import.skipped.len(), 3);
    assert_eq!(import.skipped[0], "Long: The script is too long.");
    assert!(import.skipped[1].starts_with("Broken: The script does not compile"));
    assert_eq!(import.skipped[2], "Feed 3: not an address a feed can be requested from");
    app.assert_database_count("feeds", 0).await;

    Ok(())
}

#[laravel::test]
async fn an_import_without_problems_says_what_it_did(app: Application) -> laravel::Result<()> {
    let _http = client::fake()
        .with("api.github.com/*", PUBLISHED_RELEASES)
        .prevent_stray_requests();
    let file = serde_json::to_vec(&Watchlist {
        feeds: vec![listed("laravel/rust", "Rust releases", None)],
    })?;

    app.post("/watchlist")
        .attach("watchlist", Attachment::from_data(file, "watcher-feeds.json"))
        .follow_redirects()
        .await
        .assert_inertia()
        .component("Feeds/Index")
        .flash("notice.kind", "success")
        .flash("notice.message", "Imported: 1 added, 0 updated.");

    Ok(())
}

#[laravel::test]
async fn a_watched_feed_whose_credentials_cannot_be_read_takes_the_files_script_and_shows_the_error(
    app: Application,
) -> laravel::Result<()> {
    const UNREADABLE: &str = "The stored credentials can no longer be read. Enter them again.";
    let watched = create!(Feed::factory() {
        url: "https://private.example.com/feed.xml",
        title: "Private",
        credentials: Some("sealed with a key that is gone".to_owned()),
    })
    .await?;
    let http = client::fake().prevent_stray_requests();

    let import = feeds::import(Watchlist {
        feeds: vec![listed(&watched.url, "Private", Some(DISCARD_CANDIDATES))],
    })
    .await?;

    assert_eq!(import.updated, 1);
    assert!(import.skipped.is_empty());
    http.assert_nothing_sent();
    app.assert_database_has(
        "feeds",
        json!({ "id": watched.id, "script": DISCARD_CANDIDATES, "last_error": UNREADABLE }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn folders_travel_with_the_file_and_an_older_file_leaves_them_alone(app: Application) -> laravel::Result<()> {
    let _http = client::fake().prevent_stray_requests();
    let watched = create!(Feed::factory() {
        url: "https://example.com/feed.xml",
        title: "Example",
        folder: "News".to_owned(),
    })
    .await?;
    let exported = feeds::export().await?;
    assert_eq!(exported.feeds[0].folder.as_deref(), Some("News"));

    feeds::import(serde_json::from_value(
        json!({ "feeds": [{ "url": watched.url, "title": "Example" }] }),
    )?)
    .await?;
    app.assert_database_has("feeds", json!({ "id": watched.id, "folder": "News" }))
        .await;

    feeds::import(Watchlist {
        feeds: vec![
            listed(&watched.url, "Example", None),
            WatchlistFeed {
                folder: Some("Tools".to_owned()),
                paused: Some(true),
                ..listed("https://tools.example.com/feed.xml", "Tools feed", None)
            },
        ],
    })
    .await?;
    app.assert_database_has("feeds", json!({ "id": watched.id, "folder": null }))
        .await;
    app.assert_database_has("feeds", json!({ "title": "Tools feed", "folder": "Tools" }))
        .await;

    Ok(())
}
