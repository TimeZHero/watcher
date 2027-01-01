use app::models::Feed;
use laravel::http::client;
use laravel::model::create;
use laravel::testing::prelude::*;

const NEWS: &str = include_str!("fixtures/news.rss");

#[laravel::test]
async fn a_feed_is_watched_in_a_folder_and_listed_with_it(app: Application) -> laravel::Result<()> {
    let _http = client::fake().with("*", NEWS).prevent_stray_requests();

    app.post("/feeds")
        .form([("url", "https://example.com/feed.xml"), ("folder", " News ")])
        .await
        .assert_redirect_to("/feeds");

    for page in ["/", "/feeds"] {
        app.get(page).await.assert_inertia().equals("feeds.0.folder", "News");
    }

    Ok(())
}

#[laravel::test]
async fn a_feed_moves_between_folders_without_being_fetched(app: Application) -> laravel::Result<()> {
    create!(Feed::factory() { title: "Other", folder: "Rust".to_owned() }).await?;
    let feed = create!(Feed::factory() { title: "Moved" }).await?;
    let http = client::fake().prevent_stray_requests();
    let address = format!("/feeds/{}", feed.id);

    app.get(format!("{address}/edit"))
        .await
        .assert_inertia()
        .equals("feed.folder", json!(null))
        .equals("folders", json!(["Rust"]));

    // The same name in another case is the folder that exists
    app.put(&address).form([("title", "Moved"), ("folder", "rust")]).await;
    app.assert_database_has("feeds", json!({ "id": feed.id, "folder": "Rust" }))
        .await;

    app.put(&address).form([("title", "Moved"), ("folder", "")]).await;
    app.assert_database_has("feeds", json!({ "id": feed.id, "folder": null }))
        .await;
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn a_folder_only_one_feed_uses_can_change_case(app: Application) -> laravel::Result<()> {
    let feed = create!(Feed::factory() { folder: "rust".to_owned() }).await?;

    app.put(format!("/feeds/{}", feed.id))
        .form([("title", "Only"), ("folder", "Rust")])
        .await;

    app.assert_database_has("feeds", json!({ "id": feed.id, "folder": "Rust" }))
        .await;

    Ok(())
}

#[laravel::test]
async fn a_folder_name_that_is_too_long_is_refused(app: Application) -> laravel::Result<()> {
    let feed = Feed::factory().create().await?;

    app.put(format!("/feeds/{}", feed.id))
        .from(&format!("/feeds/{}/edit", feed.id))
        .form([("title", "Long"), ("folder", &"x".repeat(101))])
        .await
        .assert_redirect_back_with_errors(&["folder"]);

    Ok(())
}
