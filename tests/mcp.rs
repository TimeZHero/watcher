use app::mcp;
use app::models::{Entry, Feed};
use laravel::http::client;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::Value;

const PUBLISHED_RELEASES: &str = include_str!("fixtures/releases.json");
const NEWS: &str = include_str!("fixtures/news.rss");

async fn call(tool: &str, arguments: Value) -> (Value, bool) {
    let response = mcp::handle(json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": { "name": tool, "arguments": arguments },
    }))
    .await
    .expect("a request gets a response");

    let result = &response["result"];
    let text = result["content"][0]["text"].as_str().expect("a tool answers with text");

    (
        serde_json::from_str(text).unwrap_or_else(|_| Value::String(text.to_owned())),
        result["isError"] == json!(true),
    )
}

#[laravel::test]
async fn the_server_introduces_itself_and_lists_its_tools(_app: Application) {
    let initialized = mcp::handle(json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": { "protocolVersion": "2025-03-26", "capabilities": {} },
    }))
    .await
    .unwrap();
    assert_eq!(initialized["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(initialized["result"]["serverInfo"]["name"], "watcher");

    let listed = mcp::handle(json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }))
        .await
        .unwrap();
    let names: Vec<&str> = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    assert_eq!(
        names,
        [
            "list_feeds",
            "add_feed",
            "preview_script",
            "update_feed",
            "remove_feed",
            "refresh_feeds",
            "list_entries",
            "export_feeds",
            "import_feeds"
        ]
    );
}

#[laravel::test]
async fn notifications_get_no_answer_and_unknown_requests_an_error(_app: Application) {
    assert_eq!(
        mcp::handle(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).await,
        None
    );

    let unknown = mcp::handle(json!({ "jsonrpc": "2.0", "id": 7, "method": "resources/list" }))
        .await
        .unwrap();
    assert_eq!(unknown["id"], 7);
    assert_eq!(unknown["error"]["code"], -32601);

    let unparsable = mcp::handle_line("{not json").await.unwrap();
    assert_eq!(unparsable["error"]["code"], -32700);
}

#[laravel::test]
async fn a_feed_is_added_with_its_script(app: Application) -> laravel::Result<()> {
    let _http = client::fake()
        .with("api.github.com/*", PUBLISHED_RELEASES)
        .prevent_stray_requests();

    let (feed, is_error) = call(
        "add_feed",
        json!({ "url": "laravel/rust", "script": "!entry.prerelease" }),
    )
    .await;

    assert!(!is_error);
    assert_eq!(feed["url"], "https://api.github.com/repos/laravel/rust/releases");
    assert_eq!(feed["refresh"], json!({ "kept": 1, "discarded": 1 }));
    app.assert_database_has("feeds", json!({ "script": "!entry.prerelease" }))
        .await;
    app.assert_database_count("entries", 1).await;

    let (again, is_error) = call("add_feed", json!({ "url": "laravel/rust" })).await;
    assert!(is_error);
    assert_eq!(again, "You're already watching that feed.");

    Ok(())
}

#[laravel::test]
async fn a_feed_with_a_broken_script_is_not_added(app: Application) {
    let _http = client::fake()
        .with("api.github.com/*", PUBLISHED_RELEASES)
        .prevent_stray_requests();

    let (message, is_error) = call("add_feed", json!({ "url": "laravel/rust", "script": "let = ;" })).await;

    assert!(is_error);
    assert!(message.as_str().unwrap().starts_with("The script does not compile"));
    app.assert_database_count("feeds", 0).await;
}

#[laravel::test]
async fn a_script_is_previewed_for_an_address_that_is_not_watched(app: Application) {
    let _http = client::fake().with("*", NEWS).prevent_stray_requests();

    let (preview, is_error) = call(
        "preview_script",
        json!({ "url": "https://feed.laravel-news.com/", "script": r#"!entry.categories.contains("Sponsor")"# }),
    )
    .await;

    assert!(!is_error);
    assert_eq!(preview["kept"][0]["title"], "Building a watchlist");
    assert_eq!(preview["discarded"][0]["title"], "Sponsored: a product");
    app.assert_database_count("feeds", 0).await;
}

#[laravel::test]
async fn updating_a_feed_keeps_what_is_left_out(app: Application) -> laravel::Result<()> {
    let feed = create!(Feed::factory() { title: "Old title", script: Some("true".to_owned()) }).await?;
    let _http = client::fake().with("*", NEWS).prevent_stray_requests();

    let (updated, is_error) = call("update_feed", json!({ "feed_id": feed.id, "title": "New title" })).await;
    assert!(!is_error);
    assert_eq!(updated["script"], "true");
    app.assert_database_has(
        "feeds",
        json!({ "id": feed.id, "title": "New title", "script": "true" }),
    )
    .await;

    let (_, is_error) = call("update_feed", json!({ "feed_id": feed.id, "script": "" })).await;
    assert!(!is_error);
    app.assert_database_has("feeds", json!({ "id": feed.id, "title": "New title", "script": null }))
        .await;

    let (message, is_error) = call("update_feed", json!({ "feed_id": feed.id, "script": "let = ;" })).await;
    assert!(is_error);
    assert!(message.as_str().unwrap().starts_with("The script does not compile"));

    Ok(())
}

#[laravel::test]
async fn feeds_and_entries_are_listed_and_removed(app: Application) -> laravel::Result<()> {
    let feed = create!(Feed::factory() { title: "Laravel News" }).await?;
    create!(Entry::factory() { feed: &feed, title: "Unread post" }).await?;
    create!(Entry::factory().read() { feed: &feed, title: "Read post" }).await?;

    let (listed, _) = call("list_feeds", json!({})).await;
    assert_eq!(listed["feeds"][0]["title"], "Laravel News");
    assert_eq!(listed["feeds"][0]["entries"], 2);
    assert_eq!(listed["feeds"][0]["unread"], 1);

    let (unread, _) = call("list_entries", json!({ "feed_id": feed.id, "unread_only": true })).await;
    assert_eq!(unread["entries"].as_array().unwrap().len(), 1);
    assert_eq!(unread["entries"][0]["title"], "Unread post");

    let (removed, is_error) = call("remove_feed", json!({ "feed_id": feed.id })).await;
    assert!(!is_error);
    assert_eq!(removed["removed"], "Laravel News");
    app.assert_database_count("feeds", 0).await;
    app.assert_database_count("entries", 0).await;

    let (message, is_error) = call("remove_feed", json!({ "feed_id": feed.id })).await;
    assert!(is_error);
    assert_eq!(message, format!("There is no feed with id {}.", feed.id));

    Ok(())
}

#[laravel::test]
async fn a_repository_is_added_and_moved_between_releases_and_tags(app: Application) {
    let _http = client::fake()
        .with(
            "api.github.com/repos/laravel/rust/releases",
            include_str!("fixtures/releases.json"),
        )
        .with(
            "github.com/laravel/rust/releases.atom",
            include_str!("fixtures/releases.atom"),
        )
        .prevent_stray_requests();

    let (added, is_error) = call("add_feed", json!({ "url": "laravel/rust", "collects": "tags" })).await;
    assert!(!is_error);
    assert_eq!(added["collects"], "tags");
    assert_eq!(added["tags_instead"], false);

    let (moved, is_error) = call("update_feed", json!({ "feed_id": added["id"], "collects": "releases" })).await;
    assert!(!is_error);
    assert_eq!(moved["collects"], "releases");
    assert_eq!(moved["refresh"]["kept"], 2);
    app.assert_database_has(
        "feeds",
        json!({ "url": "https://api.github.com/repos/laravel/rust/releases" }),
    )
    .await;
}
