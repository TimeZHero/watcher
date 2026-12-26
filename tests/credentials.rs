use app::actions::feeds::{self, Refresh};
use app::mcp;
use app::models::Feed;
use app::support::feed_credentials::{Credentials, Kind};
use laravel::http::client;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::Value;

const NEWS: &str = include_str!("fixtures/news.rss");
const PRIVATE_FEED: &str = "https://private.example.com/feed.xml";
const TOKEN: &str = "s3cret-token-value";

async fn private_feed(credentials: &Credentials) -> laravel::Result<Feed> {
    create!(Feed::factory() {
        url: PRIVATE_FEED,
        title: "Private feed",
        credentials: Some(credentials.seal()?),
    })
    .await
}

fn bearer() -> Credentials {
    Credentials::Bearer {
        token: TOKEN.to_owned(),
    }
}

#[laravel::test]
async fn a_feed_is_watched_with_a_bearer_token_that_is_never_shown_again(app: Application) -> laravel::Result<()> {
    let http = client::fake().with("*", NEWS).prevent_stray_requests();

    app.post("/feeds")
        .form([("url", PRIVATE_FEED), ("auth_kind", "bearer"), ("auth_token", TOKEN)])
        .await
        .assert_redirect_to("/feeds");

    http.assert_sent(|request| request.has_header("authorization", &format!("Bearer {TOKEN}")));
    let feed = Feed::query().first_or_fail().await?;
    let sealed = feed.credentials.clone().expect("credentials are stored");
    assert!(!sealed.contains(TOKEN));
    assert_eq!(Credentials::open(&sealed), Ok(bearer()));

    let listed = app.get("/feeds").await;
    listed.assert_inertia().equals("feeds.0.has_credentials", true);
    listed.assert_dont_see(TOKEN);
    let edited = app.get(format!("/feeds/{}/edit", feed.id)).await;
    edited.assert_inertia().equals("feed.auth_kind", "bearer");
    edited.assert_dont_see(TOKEN);
    app.get("/watchlist").await.assert_dont_see(TOKEN);
    app.get("/").await.assert_dont_see(TOKEN);

    Ok(())
}

#[laravel::test]
async fn a_name_and_password_or_a_header_of_the_publishers_own_are_sent(app: Application) {
    let http = client::fake().with("*", NEWS).prevent_stray_requests();

    app.post("/feeds")
        .form([
            ("url", "https://basic.example.com/feed.xml"),
            ("auth_kind", "basic"),
            ("auth_username", "reader"),
            ("auth_password", "secret"),
        ])
        .await
        .assert_redirect_to("/feeds");
    app.post("/feeds")
        .form([
            ("url", "https://header.example.com/feed.xml"),
            ("auth_kind", "header"),
            ("auth_name", "X-API-Key"),
            ("auth_value", "abc"),
        ])
        .await
        .assert_redirect_to("/feeds");

    http.assert_sent(|request| {
        request.url().contains("basic.example.com") && request.has_header("authorization", "Basic cmVhZGVyOnNlY3JldA==")
    });
    http.assert_sent(|request| request.url().contains("header.example.com") && request.has_header("x-api-key", "abc"));
    app.assert_database_count("feeds", 2).await;
}

#[laravel::test]
async fn credentials_are_refused_for_an_address_that_is_not_encrypted(app: Application) {
    let http = client::fake().prevent_stray_requests();

    app.post("/feeds")
        .form([
            ("url", "http://plain.example.com/feed.xml"),
            ("auth_kind", "bearer"),
            ("auth_token", TOKEN),
        ])
        .await
        .assert_invalid(&["auth_kind"]);

    http.assert_nothing_sent();
    app.assert_database_count("feeds", 0).await;
}

#[laravel::test]
async fn incomplete_or_unsafe_credentials_are_refused(app: Application) {
    let http = client::fake().prevent_stray_requests();

    for (form, field) in [
        (vec![("auth_kind", "bearer")], "auth_token"),
        (
            vec![("auth_kind", "basic"), ("auth_password", "secret")],
            "auth_username",
        ),
        (vec![("auth_kind", "header"), ("auth_value", "abc")], "auth_name"),
        (
            vec![
                ("auth_kind", "header"),
                ("auth_name", "Host"),
                ("auth_value", "internal"),
            ],
            "auth_name",
        ),
        (vec![("auth_kind", "oauth")], "auth_kind"),
    ] {
        let mut form = form;
        form.push(("url", PRIVATE_FEED));

        app.post("/feeds").form(form).await.assert_invalid(&[field]);
    }

    http.assert_nothing_sent();
    app.assert_database_count("feeds", 0).await;
}

#[laravel::test]
async fn saving_the_form_without_retyping_keeps_the_credentials(app: Application) -> laravel::Result<()> {
    let feed = private_feed(&bearer()).await?;
    let http = client::fake().with("*", NEWS).prevent_stray_requests();

    app.put(format!("/feeds/{}", feed.id))
        .form([("title", "Renamed"), ("auth_kind", "bearer"), ("auth_token", "")])
        .await
        .assert_redirect_to("/feeds");

    http.assert_nothing_sent();
    let saved = Feed::find_or_fail(feed.id).await?;
    assert_eq!(saved.title, "Renamed");
    assert_eq!(
        Credentials::open_stored(saved.credentials.as_deref()),
        Ok(Some(bearer()))
    );

    Ok(())
}

#[laravel::test]
async fn new_credentials_replace_the_old_and_read_the_feed_again(app: Application) -> laravel::Result<()> {
    let mut feed = private_feed(&bearer()).await?;
    update!(feed {
        etag: Some("\"v1\"".to_owned())
    })
    .await?;
    let http = client::fake().with("*", NEWS).prevent_stray_requests();

    app.put(format!("/feeds/{}", feed.id))
        .form([
            ("title", "Private feed"),
            ("auth_kind", "header"),
            ("auth_name", "x-api-key"),
            ("auth_value", "abc"),
        ])
        .await
        .assert_redirect_to("/feeds");

    http.assert_sent(|request| {
        request.has_header("x-api-key", "abc")
            && request.header("authorization").is_none()
            && request.header("if-none-match").is_none()
    });
    http.assert_sent_count(1);
    app.assert_database_count("entries", 2).await;
    app.get(format!("/feeds/{}/edit", feed.id))
        .await
        .assert_inertia()
        .equals("feed.auth_kind", "header");

    Ok(())
}

#[laravel::test]
async fn credentials_can_be_removed(app: Application) -> laravel::Result<()> {
    let feed = private_feed(&bearer()).await?;
    let http = client::fake().with("*", NEWS).prevent_stray_requests();

    app.put(format!("/feeds/{}", feed.id))
        .form([("title", "Private feed"), ("auth_kind", "none")])
        .await
        .assert_redirect_to("/feeds");

    http.assert_sent(|request| request.header("authorization").is_none());
    app.assert_database_has("feeds", json!({ "id": feed.id, "credentials": null }))
        .await;

    Ok(())
}

#[laravel::test]
async fn credentials_cannot_be_added_to_a_feed_that_is_not_encrypted(app: Application) -> laravel::Result<()> {
    let feed = create!(Feed::factory() { url: "http://plain.example.com/feed.xml" }).await?;
    let http = client::fake().prevent_stray_requests();

    app.put(format!("/feeds/{}", feed.id))
        .from(&format!("/feeds/{}/edit", feed.id))
        .form([("title", "Plain"), ("auth_kind", "bearer"), ("auth_token", TOKEN)])
        .await
        .assert_redirect_back_with_errors(&["auth_kind"]);

    http.assert_nothing_sent();
    app.assert_database_has("feeds", json!({ "id": feed.id, "credentials": null }))
        .await;

    Ok(())
}

#[laravel::test]
async fn refreshing_and_previewing_send_the_stored_credentials(app: Application) -> laravel::Result<()> {
    let mut feed = private_feed(&bearer()).await?;
    let http = client::fake().with("*", NEWS).prevent_stray_requests();

    assert_eq!(
        feeds::refresh(&mut feed).await?,
        Refresh::Completed { kept: 2, discarded: 0 }
    );
    app.post(format!("/feeds/{}/script-preview", feed.id))
        .form([("script", "true")])
        .await
        .assert_redirect_to(format!("/feeds/{}/edit", feed.id));

    http.assert_not_sent(|request| !request.has_header("authorization", &format!("Bearer {TOKEN}")));
    http.assert_sent_count(2);

    Ok(())
}

#[laravel::test]
async fn credentials_that_can_no_longer_be_read_fail_the_refresh_without_a_request(
    app: Application,
) -> laravel::Result<()> {
    let mut feed = create!(Feed::factory() {
        url: PRIVATE_FEED,
        credentials: Some("sealed with a key that is gone".to_owned()),
    })
    .await?;
    let http = client::fake().prevent_stray_requests();

    assert_eq!(
        feeds::refresh(&mut feed).await?,
        Refresh::Failed("The stored credentials can no longer be read. Enter them again.".to_owned())
    );

    http.assert_nothing_sent();
    app.get(format!("/feeds/{}/edit", feed.id))
        .await
        .assert_inertia()
        .equals("feed.auth_kind", Value::Null);

    Ok(())
}

async fn call(tool: &str, arguments: Value) -> (String, bool) {
    let response = mcp::handle(json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": { "name": tool, "arguments": arguments },
    }))
    .await
    .expect("a request gets a response");

    (
        response["result"]["content"][0]["text"]
            .as_str()
            .expect("a tool answers with text")
            .to_owned(),
        response["result"]["isError"] == json!(true),
    )
}

#[laravel::test]
async fn an_agent_can_set_credentials_but_never_reads_them_back(_app: Application) -> laravel::Result<()> {
    let http = client::fake().with("*", NEWS).prevent_stray_requests();

    let (added, is_error) = call(
        "add_feed",
        json!({ "url": PRIVATE_FEED, "script": "true", "auth": { "kind": "bearer", "token": TOKEN } }),
    )
    .await;
    assert!(!is_error);
    assert!(added.contains(r#""authenticated":true"#));
    http.assert_sent_count(1);
    http.assert_sent(|request| request.has_header("authorization", &format!("Bearer {TOKEN}")));

    let feed = Feed::query().first_or_fail().await?;
    assert_eq!(
        Credentials::open_stored(feed.credentials.as_deref())?.map(|credentials| credentials.kind()),
        Some(Kind::Bearer)
    );

    let (renamed, _) = call("update_feed", json!({ "feed_id": feed.id, "title": "Renamed" })).await;
    assert!(renamed.contains(r#""authenticated":true"#));
    for tool in ["list_feeds", "export_feeds", "list_entries"] {
        let (answer, _) = call(tool, json!({})).await;
        assert!(!answer.contains(TOKEN), "{tool} must not return the token");
    }
    assert!(!added.contains(TOKEN) && !renamed.contains(TOKEN));

    let (removed, is_error) = call("update_feed", json!({ "feed_id": feed.id, "auth": { "kind": "none" } })).await;
    assert!(!is_error);
    assert!(removed.contains(r#""authenticated":false"#));

    let (refused, is_error) = call(
        "update_feed",
        json!({ "feed_id": feed.id, "auth": { "kind": "header", "name": "Host", "value": "internal" } }),
    )
    .await;
    assert!(is_error);
    assert_eq!(refused, "The host header is set by Watcher itself.");

    Ok(())
}

#[laravel::test]
async fn a_feed_that_asks_for_a_sign_in_says_so(app: Application) -> laravel::Result<()> {
    let mut feed = create!(Feed::factory() { url: PRIVATE_FEED }).await?;
    let _http = client::fake().with("*", 401).prevent_stray_requests();

    assert_eq!(
        feeds::refresh(&mut feed).await?,
        Refresh::Failed("The address asks for a sign-in. Add credentials to the feed.".to_owned())
    );
    app.post("/feeds")
        .form([("url", "https://other.example.com/feed.xml")])
        .await
        .assert_invalid(&["url"]);
    app.assert_database_count("feeds", 1).await;

    Ok(())
}

#[laravel::test]
async fn refused_credentials_fail_the_refresh_and_show_on_the_feed(app: Application) -> laravel::Result<()> {
    let mut feed = private_feed(&bearer()).await?;

    for status in [401, 403] {
        let _http = client::fake().with("*", status).prevent_stray_requests();

        assert_eq!(
            feeds::refresh(&mut feed).await?,
            Refresh::Failed("The address refused the credentials. Check them and enter them again.".to_owned())
        );
    }

    let listed = app.get("/feeds").await;
    listed.assert_inertia().equals(
        "feeds.0.last_error",
        "The address refused the credentials. Check them and enter them again.",
    );
    app.get("/").await.assert_inertia().equals("feeds.0.has_error", true);

    Ok(())
}

#[laravel::test]
async fn an_agent_replaces_credentials_in_full_and_the_feed_is_read_with_the_new_ones(
    _app: Application,
) -> laravel::Result<()> {
    let feed = private_feed(&bearer()).await?;
    let http = client::fake().with("*", NEWS).prevent_stray_requests();

    let (updated, is_error) = call(
        "update_feed",
        json!({ "feed_id": feed.id, "auth": { "kind": "header", "name": "X-Api-Key", "value": "another-secret" } }),
    )
    .await;

    assert!(!is_error);
    assert!(updated.contains(r#""authenticated":true"#));
    assert!(!updated.contains("another-secret"));
    http.assert_sent_count(1);
    http.assert_sent(|request| request.has_header("x-api-key", "another-secret"));
    http.assert_not_sent(|request| request.has_header("authorization", &format!("Bearer {TOKEN}")));
    let stored = Feed::query().first_or_fail().await?;
    assert_eq!(
        Credentials::open_stored(stored.credentials.as_deref())?.map(|credentials| credentials.kind()),
        Some(Kind::Header)
    );

    Ok(())
}

#[laravel::test]
async fn an_agent_cannot_add_a_feed_with_incomplete_credentials(app: Application) {
    let http = client::fake().prevent_stray_requests();

    let (refused, is_error) = call("add_feed", json!({ "url": PRIVATE_FEED, "auth": { "kind": "bearer" } })).await;

    assert!(is_error);
    assert!(refused.contains("token"), "{refused}");
    http.assert_nothing_sent();
    app.assert_database_count("feeds", 0).await;
}

#[laravel::test]
async fn credentials_that_can_no_longer_be_read_stop_a_preview_and_a_move_without_a_request(
    app: Application,
) -> laravel::Result<()> {
    const UNREADABLE: &str = "The stored credentials can no longer be read. Enter them again.";
    let feed = create!(Feed::factory() {
        url: "https://api.github.com/repos/laravel/rust/releases",
        credentials: Some("sealed with a key that is gone".to_owned()),
    })
    .await?;
    let http = client::fake().prevent_stray_requests();

    app.post(format!("/feeds/{}/script-preview", feed.id))
        .form([("script", "true")])
        .follow_redirects()
        .await
        .assert_inertia()
        .flash("preview.error", UNREADABLE)
        .flash("preview.kept", json!([]));
    let (previewed, is_error) = call("preview_script", json!({ "feed_id": feed.id, "script": "true" })).await;
    assert!(is_error);
    assert_eq!(previewed, UNREADABLE);
    let (moved, is_error) = call("update_feed", json!({ "feed_id": feed.id, "collects": "tags" })).await;
    assert!(is_error);
    assert_eq!(moved, UNREADABLE);

    http.assert_nothing_sent();
    app.assert_database_has("feeds", json!({ "id": feed.id, "url": feed.url }))
        .await;

    Ok(())
}

#[laravel::test]
async fn the_edit_form_refuses_incomplete_credentials_and_keeps_the_stored_ones(
    app: Application,
) -> laravel::Result<()> {
    let feed = private_feed(&bearer()).await?;
    let http = client::fake().prevent_stray_requests();

    app.put(format!("/feeds/{}", feed.id))
        .form([
            ("title", "Private feed"),
            ("auth_kind", "basic"),
            ("auth_password", "secret"),
        ])
        .await
        .assert_invalid(&["auth_username"]);

    http.assert_nothing_sent();
    let stored = Feed::query().first_or_fail().await?;
    assert_eq!(Credentials::open_stored(stored.credentials.as_deref())?, Some(bearer()));

    Ok(())
}
