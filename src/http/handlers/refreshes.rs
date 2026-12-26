use laravel::prelude::*;

use super::notify;
use crate::actions::feeds::{self, Refresh};
use crate::models::Feed;

#[laravel::input]
#[validate(anyone)]
pub struct StoreRefresh {
    feed: Option<i64>,
}

/// Refreshes every feed now, or only one when `feed` is given.
pub async fn store(Valid(input): Valid<StoreRefresh>) -> laravel::Result<Redirect> {
    let Some(feed_id) = input.feed else {
        feeds::refresh_all().await?;

        notify("success", "Refreshed every feed that is not paused.")?;

        return Ok(Redirect::back());
    };

    let mut feed = Feed::find_or_fail(feed_id).await?;

    match feeds::refresh(&mut feed).await? {
        Refresh::Completed { kept, discarded } => notify(
            "success",
            format!("Refreshed {}: {kept} kept, {discarded} discarded.", feed.title),
        )?,
        Refresh::Unchanged => notify("success", format!("Refreshed {}: nothing new.", feed.title))?,
        Refresh::Failed(message) => notify("failure", format!("{}: {message}", feed.title))?,
    }

    Ok(Redirect::back())
}
