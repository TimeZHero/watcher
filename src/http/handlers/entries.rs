use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::models::{Entry, Feed};

const ENTRIES_PER_PAGE: u64 = 30;

#[laravel::query]
pub struct EntryFilters {
    feed: Option<i64>,
    show: Option<String>,
}

#[derive(Serialize)]
struct FeedLink {
    id: i64,
    title: String,
    folder: Option<String>,
    unread: u64,
    has_error: bool,
    is_paused: bool,
}

#[derive(Serialize)]
struct EntryRow {
    id: i64,
    title: String,
    url: String,
    author: Option<String>,
    content: Option<String>,
    published_at: Timestamp,
    is_read: bool,
    feed_id: i64,
    feed_title: String,
    feed_site_url: Option<String>,
}

pub async fn index(Query(filters): Query<EntryFilters>) -> laravel::Result<Page> {
    let shows_read = filters.show.as_deref() == Some("all");

    let feeds: Vec<FeedLink> = Feed::query()
        .with_count_where(Feed::entries, Entry::read_at.is_null())
        .scope(Feed::by_title)
        .get()
        .await?
        .into_iter()
        .map(|feed| FeedLink {
            id: feed.id,
            unread: feed.entries.count(),
            has_error: feed.last_error.is_some(),
            is_paused: feed.paused_at.is_some(),
            title: feed.title,
            folder: feed.folder,
        })
        .collect();
    let total_unread: u64 = feeds.iter().map(|feed| feed.unread).sum();
    let selected_feed = filters.feed.filter(|id| feeds.iter().any(|feed| feed.id == *id));

    let mut query = Entry::query().with(Entry::feed);
    if let Some(feed_id) = selected_feed {
        query = query.filter(Entry::feed_id.eq(feed_id));
    }
    if !shows_read {
        query = query.filter(Entry::read_at.is_null());
    }

    // Lazy: marking an entry read reloads only the counts, and must not pay for the list
    let entries = inertia::lazy(async move || {
        let page = query
            .order_by(Entry::published_at.desc())
            .order_by(Entry::id.desc())
            .paginate(ENTRIES_PER_PAGE)
            .await?
            .with_query_string()
            .map(|entry| EntryRow {
                id: entry.id,
                is_read: entry.read_at.is_some(),
                feed_id: entry.feed_id,
                feed_title: entry.feed.title.clone(),
                feed_site_url: entry.feed.site_url.clone(),
                title: entry.title,
                url: entry.url,
                author: entry.author,
                content: entry.content,
                published_at: entry.published_at,
            });

        Ok::<_, laravel::Error>(page)
    });

    Ok(inertia::render(
        "Entries/Index",
        props! { feeds, entries => entries, total_unread, selected_feed, shows_read },
    ))
}
