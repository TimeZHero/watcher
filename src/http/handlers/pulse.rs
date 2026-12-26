use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::models::Feed;

#[derive(Serialize)]
pub struct Pulse {
    /// Changes whenever a feed is added, removed, refreshed, paused or edited.
    stamp: String,
}

/// Lets an open page ask "did anything change?" for the price of two aggregate queries,
/// so it reloads its data only when there is something new.
pub async fn show() -> laravel::Result<Json<Pulse>> {
    let feed_count = Feed::query().count().await?;
    let latest_change: Option<Timestamp> = Feed::query().max(Feed::updated_at).await?;

    Ok(Json(Pulse {
        stamp: format!(
            "{}-{}",
            feed_count,
            latest_change.map_or(0, |changed_at| changed_at.as_millisecond())
        ),
    }))
}
