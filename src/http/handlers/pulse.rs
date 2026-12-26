use laravel::prelude::*;
use serde::Serialize;

use crate::models::Feed;

#[derive(Serialize)]
pub struct Pulse {
    /// Changes whenever a feed is added, removed, refreshed, paused or edited.
    stamp: String,
}

/// Lets an open page ask "did anything change?" for the price of one small query,
/// so it reloads its data only when there is something new.
pub async fn show() -> laravel::Result<Json<Pulse>> {
    let feeds = Feed::all().await?;
    let latest_change = feeds.iter().map(|feed| feed.updated_at).max();

    Ok(Json(Pulse {
        stamp: format!(
            "{}-{}",
            feeds.len(),
            latest_change.map_or(0, |changed_at| changed_at.as_millisecond())
        ),
    }))
}
