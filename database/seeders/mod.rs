use laravel::db::seeder;
use laravel::model::{create, update};
use laravel::prelude::*;

use crate::models::{Entry, Feed};
use crate::support::feed_credentials::Credentials;

const DISCARD_PRERELEASES: &str = "// Skip release candidates, betas and alphas\n!entry.prerelease\n";

#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    let mut releases = feed(
        "https://api.github.com/repos/laravel/rust/releases",
        "laravel/rust releases",
        None,
        None,
    )
    .await?;
    let mut news = feed("https://example.com/news.xml", "Example news", None, None).await?;
    feed(
        "https://api.github.com/repos/laravel/framework/releases",
        "laravel/framework releases",
        Some(DISCARD_PRERELEASES),
        None,
    )
    .await?;
    feed(
        "https://github.com/laravel/rust/releases.atom",
        "laravel/rust tags",
        None,
        None,
    )
    .await?;
    let mut issue = feed(
        "https://api.github.com/repos/rust-lang/rust/issues/1",
        "#1 Thread a session or semantic context through IL",
        None,
        None,
    )
    .await?;
    for foldered in [&mut releases, &mut issue] {
        update!(foldered {
            folder: Some("Rust".to_owned())
        })
        .await?;
    }
    update!(news {
        folder: Some("News".to_owned())
    })
    .await?;
    let mut paused = feed("https://blog.rust-lang.org/feed.xml", "Rust Blog (paused)", None, None).await?;
    update!(paused {
        paused_at: laravel::now()
    })
    .await?;
    let mut unreachable = feed(
        "https://example.invalid/feed.xml",
        "Unreachable feed",
        None,
        Some("The address could not be reached."),
    )
    .await?;
    update!(unreachable {
        unreachable_since: laravel::now().minus(2.hours())
    })
    .await?;
    // Still within the hour in which an unreachable feed is tried again without a warning
    let mut retrying = feed(
        "https://retrying.example.invalid/feed.xml",
        "Feed being tried again",
        None,
        None,
    )
    .await?;
    update!(retrying {
        unreachable_since: laravel::now()
    })
    .await?;

    let mut private = feed(
        "https://example.invalid/private.xml",
        "Private feed (signed in)",
        None,
        Some("The address could not be reached."),
    )
    .await?;
    let seeded_credentials = Credentials::Bearer {
        token: "seeded-token".to_owned(),
    };
    update!(private {
        credentials: Some(seeded_credentials.seal()?),
        unreachable_since: laravel::now().minus(2.hours()),
    })
    .await?;

    entry(&releases, "seed-unread", "Seeded unread entry", false).await?;
    entry(&releases, "seed-read", "Seeded read entry", true).await?;
    entry(&news, "seed-news", "Seeded entry with formatted content", false).await?;

    Ok(())
}

async fn feed(url: &str, title: &str, script: Option<&str>, last_error: Option<&str>) -> laravel::Result<Feed> {
    Feed::first_or_create(
        Feed::url.eq(url),
        create!(Feed {
            title,
            script: script.map(str::to_owned),
            last_error: last_error.map(str::to_owned),
            ..
        }),
    )
    .await
}

async fn entry(feed: &Feed, guid: &str, title: &str, is_read: bool) -> laravel::Result<Entry> {
    Entry::first_or_create(
        Entry::feed_id.eq(feed.id) & Entry::guid.eq(guid),
        create!(Entry {
            title,
            url: feed.url.clone(),
            author: "Seeder".to_owned(),
            content:
                "<p>Seeded content with <strong>formatting</strong> and a <a href=\"https://laravel.com\">link</a>.</p>"
                    .to_owned(),
            published_at: laravel::now().minus(1.days()),
            read_at: is_read.then(laravel::now),
            ..
        }),
    )
    .await
}
