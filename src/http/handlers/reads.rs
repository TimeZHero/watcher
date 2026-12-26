use laravel::model::update;
use laravel::prelude::*;

use crate::models::Entry;

#[laravel::input]
#[validate(anyone)]
pub struct MarkRead {
    feed: Option<i64>,
}

/// Marks every unread entry as read, or only one feed's when `feed` is given.
pub async fn store(Valid(input): Valid<MarkRead>) -> laravel::Result<Redirect> {
    let mut unread = Entry::query().filter(Entry::read_at.is_null());
    if let Some(feed_id) = input.feed {
        unread = unread.filter(Entry::feed_id.eq(feed_id));
    }

    let marked = update!(unread {
        read_at: laravel::now()
    })
    .await?;
    tracing::info!(feed = input.feed, marked, "entries marked as read");

    Ok(Redirect::back())
}
