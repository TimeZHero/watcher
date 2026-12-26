use laravel::http::{Download, UploadedFile};
use laravel::prelude::*;
use laravel::validation::invalid;

use super::notify;
use crate::actions::feeds::{self, MAX_WATCHLIST_FEEDS, Watchlist};

pub async fn show() -> laravel::Result<Download> {
    let watchlist = serde_json::to_string_pretty(&feeds::export().await?)?;

    Ok(Download::new("watcher-feeds.json", watchlist))
}

#[laravel::input]
#[validate(anyone)]
pub struct ImportWatchlist {
    #[validate(required, extensions("json"), max_kilobytes(1024))]
    watchlist: UploadedFile,
}

pub async fn store(Valid(input): Valid<ImportWatchlist>) -> laravel::Result<Redirect> {
    let Ok(watchlist) = serde_json::from_slice::<Watchlist>(&input.watchlist.bytes().await?) else {
        invalid!(watchlist => "That file is not a Watcher export.");
    };
    if watchlist.feeds.len() > MAX_WATCHLIST_FEEDS {
        invalid!(watchlist => format!("A file may list at most {MAX_WATCHLIST_FEEDS} feeds."));
    }

    let import = feeds::import(watchlist).await?;
    let summary = format!("Imported: {} added, {} updated.", import.added, import.updated);

    if import.skipped.is_empty() {
        notify("success", summary)?;
    } else {
        notify("failure", format!("{summary} Skipped: {}", import.skipped.join("; ")))?;
    }

    Ok(Redirect::to("/feeds"))
}
