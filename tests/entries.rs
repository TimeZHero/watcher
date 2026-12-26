use app::models::{Entry, Feed};
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn unread_entries_are_listed_newest_first(app: Application) -> laravel::Result<()> {
    let feed = create!(Feed::factory() { title: "Laravel News" }).await?;
    create!(Entry::factory() { feed: &feed, title: "Older post", published_at: laravel::now().minus(2.days()) })
        .await?;
    create!(Entry::factory() { feed: &feed, title: "Newer post", published_at: laravel::now().minus(1.days()) })
        .await?;
    create!(Entry::factory().read() { feed: &feed, title: "Read post" }).await?;

    app.get("/")
        .await
        .assert_inertia()
        .component("Entries/Index")
        .has_count("entries.data", 2)
        .equals("entries.data.0.title", "Newer post")
        .equals("entries.data.1.title", "Older post")
        .equals("shows_read", false);

    app.get("/?show=all")
        .await
        .assert_inertia()
        .has_count("entries.data", 3)
        .equals("entries.data.0.title", "Read post")
        .equals("entries.data.0.is_read", true)
        .equals("shows_read", true);

    Ok(())
}

#[laravel::test]
async fn entries_can_be_narrowed_to_one_feed(app: Application) -> laravel::Result<()> {
    let news = create!(Feed::factory() { title: "Laravel News" }).await?;
    let releases = create!(Feed::factory() { title: "Releases" }).await?;
    create!(Entry::factory() { feed: &news, title: "A news post" }).await?;
    create!(Entry::factory() { feed: &releases, title: "v1.0.0" }).await?;

    app.get(format!("/?feed={}", releases.id))
        .await
        .assert_inertia()
        .has_count("entries.data", 1)
        .equals("entries.data.0.title", "v1.0.0")
        .equals("selected_feed", releases.id);

    Ok(())
}

#[laravel::test]
async fn stored_content_reaches_the_page_as_html(app: Application) -> laravel::Result<()> {
    create!(Entry::factory() { content: "<h2>Fixed</h2>".to_owned() }).await?;

    app.get("/")
        .await
        .assert_inertia()
        .equals("entries.data.0.content", "<h2>Fixed</h2>");

    Ok(())
}

#[laravel::test]
async fn pages_forbid_inline_script(app: Application) -> laravel::Result<()> {
    app.get("/")
        .await
        .assert_ok()
        .assert_header_contains("content-security-policy", "default-src 'self'")
        .assert_header("referrer-policy", "same-origin");

    Ok(())
}

#[laravel::test]
async fn an_entry_can_be_marked_read_and_unread(app: Application) -> laravel::Result<()> {
    let entry = Entry::factory().create().await?;

    app.post(format!("/entries/{}/read", entry.id))
        .from("/")
        .await
        .assert_redirect_to("/");
    assert!(Entry::find_or_fail(entry.id).await?.read_at.is_some());

    app.delete(format!("/entries/{}/read", entry.id))
        .from("/?show=all")
        .await
        .assert_redirect_to("/?show=all");
    assert!(Entry::find_or_fail(entry.id).await?.read_at.is_none());

    Ok(())
}

#[laravel::test]
async fn all_entries_or_one_feeds_entries_can_be_marked_read(app: Application) -> laravel::Result<()> {
    let news = Feed::factory().create().await?;
    let releases = Feed::factory().create().await?;
    create!(Entry::factory() { feed: &news }).await?;
    create!(Entry::factory() { feed: &releases }).await?;

    app.post("/reads")
        .from("/")
        .form([("feed", news.id.to_string())])
        .await
        .assert_redirect_to("/");
    assert_eq!(Entry::query().filter(Entry::read_at.is_null()).count().await?, 1);

    app.post("/reads").from("/").await.assert_redirect_to("/");
    assert_eq!(Entry::query().filter(Entry::read_at.is_null()).count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn the_sidebar_counts_unread_entries_per_feed(app: Application) -> laravel::Result<()> {
    let feed = create!(Feed::factory() { title: "Laravel News", last_error: "Down".to_owned() }).await?;
    create!(Entry::factory() { feed: &feed }).await?;
    create!(Entry::factory() { feed: &feed }).await?;
    create!(Entry::factory().read() { feed: &feed }).await?;

    app.get("/")
        .await
        .assert_inertia()
        .equals("total_unread", 2)
        .equals("feeds.0.title", "Laravel News")
        .equals("feeds.0.unread", 2)
        .equals("feeds.0.has_error", true);

    Ok(())
}

#[laravel::test]
async fn the_pulse_changes_when_a_feed_does(app: Application) -> laravel::Result<()> {
    let stamp = async || -> String {
        app.get("/pulse").await.assert_ok().json()["stamp"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    };

    let empty = stamp().await;
    let feed = Feed::factory().create().await?;
    let watched = stamp().await;
    assert_ne!(empty, watched);
    assert_eq!(watched, stamp().await);

    app.post(format!("/feeds/{}/pause", feed.id)).from("/feeds").await;
    assert_ne!(watched, stamp().await);

    Ok(())
}
