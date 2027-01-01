use app::actions::feeds::MAX_WATCHLIST_FEEDS;
use app::mcp;
use app::models::{Entry, Feed};
use app::support::feed_script::MAX_SCRIPT_CHARACTERS;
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
            "api.github.com/repos/laravel/rust/releases?per_page=10",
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

#[laravel::test]
async fn a_line_is_answered_like_a_message(_app: Application) {
    let pong = mcp::handle_line(r#"{"jsonrpc":"2.0","id":3,"method":"ping"}"#)
        .await
        .unwrap();

    assert_eq!(pong["id"], 3);
    assert_eq!(pong["result"], json!({}));
}

#[laravel::test]
async fn an_unknown_tool_and_wrong_arguments_are_refused(app: Application) {
    let unknown = mcp::handle(json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": { "name": "drop_everything" },
    }))
    .await
    .unwrap();
    assert_eq!(unknown["error"]["code"], -32602);
    assert_eq!(unknown["error"]["message"], "Unknown tool: drop_everything");

    let (message, is_error) = call("remove_feed", json!({ "feed_id": "one" })).await;
    assert!(is_error);
    assert!(message.as_str().unwrap().starts_with("Invalid arguments"));
    app.assert_database_count("feeds", 0).await;
}

#[laravel::test]
async fn feeds_are_refreshed_one_by_one_or_all_at_once(_app: Application) -> laravel::Result<()> {
    let news = create!(Feed::factory() { url: "https://feed.laravel-news.com/" }).await?;
    let broken = create!(Feed::factory() { url: "https://broken.example.com/feed.xml" }).await?;
    let http = client::fake()
        .with("feed.laravel-news.com", NEWS)
        .with("broken.example.com/*", 503)
        .prevent_stray_requests();

    let (refreshed, is_error) = call("refresh_feeds", json!({ "feed_id": news.id })).await;
    assert!(!is_error);
    assert_eq!(refreshed["refresh"], json!({ "kept": 2, "discarded": 0 }));

    let (failed, _) = call("refresh_feeds", json!({ "feed_id": broken.id })).await;
    assert_eq!(failed["refresh"]["error"], "The address answered with status 503.");
    assert_eq!(failed["last_error"], "The address answered with status 503.");

    let (all, is_error) = call("refresh_feeds", json!({})).await;
    assert!(!is_error);
    assert_eq!(all["feeds"].as_array().unwrap().len(), 2);
    http.assert_sent_count(4);

    let (message, is_error) = call("refresh_feeds", json!({ "feed_id": 999 })).await;
    assert!(is_error);
    assert_eq!(message, "There is no feed with id 999.");

    Ok(())
}

#[laravel::test]
async fn the_watchlist_is_exported_and_imported(app: Application) -> laravel::Result<()> {
    create!(Feed::factory() {
        url: "https://example.com/feed.xml",
        title: "Example",
        script: Some("true".to_owned()),
    })
    .await?;
    let _http = client::fake().with("*", NEWS).prevent_stray_requests();

    let (exported, is_error) = call("export_feeds", json!({})).await;
    assert!(!is_error);
    assert_eq!(
        exported["feeds"][0],
        json!({ "url": "https://example.com/feed.xml", "title": "Example", "script": "true", "folder": "", "paused": false })
    );

    let (imported, is_error) = call(
        "import_feeds",
        json!({ "feeds": [{ "url": "https://feed.laravel-news.com/" }] }),
    )
    .await;
    assert!(!is_error);
    assert_eq!(imported["added"], 1);
    app.assert_database_count("feeds", 2).await;

    let too_many: Vec<Value> = (0..=MAX_WATCHLIST_FEEDS)
        .map(|number| json!({ "url": format!("https://example.com/{number}.xml") }))
        .collect();
    let (message, is_error) = call("import_feeds", json!({ "feeds": too_many })).await;
    assert!(is_error);
    assert_eq!(
        message,
        format!("At most {MAX_WATCHLIST_FEEDS} feeds can be imported at once.")
    );
    app.assert_database_count("feeds", 2).await;

    Ok(())
}

#[laravel::test]
async fn a_preview_needs_a_feed_or_an_address_and_a_script_of_bounded_length(app: Application) -> laravel::Result<()> {
    let feed = create!(Feed::factory() { url: "https://feed.laravel-news.com/" }).await?;
    let http = client::fake().with("*", NEWS).prevent_stray_requests();

    let (preview, is_error) = call(
        "preview_script",
        json!({ "feed_id": feed.id, "script": r#"entry.title != "Sponsored: a product""# }),
    )
    .await;
    assert!(!is_error);
    assert_eq!(preview["kept"].as_array().unwrap().len(), 1);
    assert_eq!(preview["discarded"].as_array().unwrap().len(), 1);
    app.assert_database_count("entries", 0).await;
    http.assert_sent_count(1);

    let too_long = "x".repeat(MAX_SCRIPT_CHARACTERS + 1);
    for (arguments, expected) in [
        (
            json!({ "feed_id": 999, "script": "true" }),
            "There is no feed with id 999.",
        ),
        (json!({ "script": "true" }), "Give either feed_id or url."),
        (
            json!({ "url": "not an address", "script": "true" }),
            "Enter a feed URL starting with http:// or https://, a GitHub repository as owner/repo, or the address of a GitHub issue.",
        ),
        (
            json!({ "feed_id": feed.id, "script": too_long }),
            "The script is longer than 20000 characters.",
        ),
    ] {
        let (message, is_error) = call("preview_script", arguments).await;
        assert!(is_error);
        assert_eq!(message, expected);
    }
    http.assert_sent_count(1);

    Ok(())
}

#[laravel::test]
async fn a_feed_is_paused_and_resumed(app: Application) -> laravel::Result<()> {
    let feed = create!(Feed::factory() { url: "https://feed.laravel-news.com/" }).await?;
    let http = client::fake().with("*", NEWS).prevent_stray_requests();

    let (paused, is_error) = call("update_feed", json!({ "feed_id": feed.id, "paused": true })).await;
    assert!(!is_error);
    assert_eq!(paused["paused"], true);
    http.assert_nothing_sent();

    let (resumed, is_error) = call("update_feed", json!({ "feed_id": feed.id, "paused": false })).await;
    assert!(!is_error);
    assert_eq!(resumed["paused"], false);
    assert_eq!(resumed["refresh"], json!({ "kept": 2, "discarded": 0 }));
    app.assert_database_count("entries", 2).await;
    http.assert_sent_count(1);

    Ok(())
}

#[laravel::test]
async fn changes_that_cannot_be_made_are_explained(app: Application) -> laravel::Result<()> {
    let feed = create!(Feed::factory() { url: "https://feed.laravel-news.com/" }).await?;
    let _http = client::fake().prevent_stray_requests();
    let too_long = "x".repeat(MAX_SCRIPT_CHARACTERS + 1);

    let (message, is_error) = call("update_feed", json!({ "feed_id": 999, "title": "Gone" })).await;
    assert!(is_error);
    assert_eq!(message, "There is no feed with id 999.");

    let (message, is_error) = call("update_feed", json!({ "feed_id": feed.id, "script": too_long })).await;
    assert!(is_error);
    assert_eq!(message, "The script is longer than 20000 characters.");

    let (message, is_error) = call("update_feed", json!({ "feed_id": feed.id, "collects": "tags" })).await;
    assert!(is_error);
    assert_eq!(
        message,
        "Only a GitHub repository can switch between releases and tags."
    );

    let (message, is_error) = call("add_feed", json!({ "url": "laravel/rust", "script": too_long })).await;
    assert!(is_error);
    assert_eq!(message, "The script is longer than 20000 characters.");
    app.assert_database_count("feeds", 1).await;

    Ok(())
}

#[laravel::test]
async fn resuming_while_changing_the_script_fetches_the_feed_once(_app: Application) -> laravel::Result<()> {
    let mut feed = create!(Feed::factory() { url: "https://feed.laravel-news.com/" }).await?;
    app::actions::feeds::pause(&mut feed).await?;
    let http = client::fake().with("*", NEWS).prevent_stray_requests();

    let (updated, is_error) = call(
        "update_feed",
        json!({ "feed_id": feed.id, "paused": false, "script": r#"!entry.categories.contains("Sponsor")"# }),
    )
    .await;

    assert!(!is_error);
    assert_eq!(updated["paused"], false);
    assert_eq!(updated["refresh"], json!({ "kept": 1, "discarded": 1 }));
    http.assert_sent_count(1);

    Ok(())
}

#[laravel::test]
async fn request_lines_are_answered_one_per_line_until_the_input_ends(_app: Application) -> laravel::Result<()> {
    let input = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#,
        "\n\n",
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        "\n",
        "not json\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#,
    );
    let mut output = Vec::new();

    mcp::answer(input.as_bytes(), &mut output).await?;

    let answers: Vec<Value> = String::from_utf8(output)
        .expect("answers are text")
        .lines()
        .map(|line| serde_json::from_str(line).expect("every line is one JSON message"))
        .collect();
    assert_eq!(answers.len(), 3);
    assert_eq!(answers[0]["id"], 1);
    assert_eq!(answers[1]["error"]["code"], -32700);
    assert_eq!(answers[2]["id"], 2);

    Ok(())
}

#[laravel::test]
async fn refreshing_a_feed_that_did_not_change_says_so(app: Application) -> laravel::Result<()> {
    let feed = create!(Feed::factory() {
        url: "https://feed.laravel-news.com/",
        etag: Some("\"v1\"".to_owned()),
    })
    .await?;
    let http = client::fake().with("*", 304).prevent_stray_requests();

    let (refreshed, is_error) = call("refresh_feeds", json!({ "feed_id": feed.id })).await;

    assert!(!is_error);
    assert_eq!(refreshed["refresh"], json!({ "unchanged": true }));
    assert_eq!(refreshed["last_error"], Value::Null);
    http.assert_sent(|request| request.has_header("if-none-match", "\"v1\""));
    app.assert_database_empty("entries").await;

    Ok(())
}

#[laravel::test]
async fn a_feed_is_moved_between_folders(app: Application) -> laravel::Result<()> {
    let feed = Feed::factory().create().await?;

    let (moved, is_error) = call("update_feed", json!({ "feed_id": feed.id, "folder": "News" })).await;
    assert!(!is_error);
    assert_eq!(moved["folder"], "News");

    call("update_feed", json!({ "feed_id": feed.id, "title": "Renamed" })).await;
    let (listed, _) = call("list_feeds", json!({})).await;
    assert_eq!(listed["feeds"][0]["folder"], "News");

    call("update_feed", json!({ "feed_id": feed.id, "folder": "" })).await;
    app.assert_database_has("feeds", json!({ "id": feed.id, "folder": null }))
        .await;

    Ok(())
}
