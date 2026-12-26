use laravel::prelude::*;

use super::notify;
use crate::actions::feeds::{self, Refresh};
use crate::models::Feed;

pub async fn store(mut feed: Feed) -> laravel::Result<Redirect> {
    feeds::pause(&mut feed).await?;
    notify(
        "info",
        format!("Paused {}. It stays as it is until you resume it.", feed.title),
    )?;

    Ok(Redirect::back())
}

pub async fn destroy(mut feed: Feed) -> laravel::Result<Redirect> {
    match feeds::resume(&mut feed).await? {
        Refresh::Completed { .. } | Refresh::Unchanged => notify("success", format!("Resumed {}.", feed.title))?,
        Refresh::Failed(message) => notify("failure", format!("Resumed {}, but: {message}", feed.title))?,
    }

    Ok(Redirect::back())
}
