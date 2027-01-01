pub mod entries;
pub mod entry_reads;
pub mod feeds;
pub mod pauses;
pub mod pulse;
pub mod reads;
pub mod refreshes;
pub mod script_previews;
pub mod script_trials;
pub mod update_checks;
pub mod updates;
pub mod watchlist;

use laravel::inertia;
use serde_json::json;

/// Shows a one-off message on the next page: `kind` is `success`, `info` or `failure`.
fn notify(kind: &str, message: impl Into<String>) -> laravel::Result<()> {
    inertia::flash("notice", json!({ "kind": kind, "message": message.into() }))
}
