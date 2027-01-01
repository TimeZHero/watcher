use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::actions::updates::{self, Version};
use crate::models::Feed;

#[derive(Serialize)]
pub struct Pulse {
    /// Changes whenever a feed is added, removed, refreshed, paused or edited, and when an update is found or installed.
    stamp: String,
    /// Tells a page that started an update when the new version is up.
    version: String,
}

/// Lets an open page ask "did anything change?" for the price of two aggregate queries,
/// so it reloads its data only when there is something new.
pub async fn show() -> laravel::Result<Json<Pulse>> {
    let feed_count = Feed::query().count().await?;
    let latest_change: Option<Timestamp> = Feed::query().max(Feed::updated_at).await?;

    let version = Version::running().to_string();
    let update = updates::available()
        .await?
        .map(|update| update.to_string())
        .unwrap_or_default();

    Ok(Json(Pulse {
        stamp: format!(
            "{}-{}-{version}-{update}",
            feed_count,
            latest_change.map_or(0, |changed_at| changed_at.as_millisecond())
        ),
        version,
    }))
}
