use laravel::prelude::*;

use crate::http::handlers::{
    entries, entry_reads, feeds, pauses, pulse, reads, refreshes, script_previews, script_trials, update_checks,
    updates, watchlist,
};

pub fn routes(route: &mut Router) {
    route.get("/", entries::index);
    route.post("/entries/{entry}/read", entry_reads::store);
    route.delete("/entries/{entry}/read", entry_reads::destroy);
    route.post("/reads", reads::store);

    route.get("/feeds", feeds::index);
    route.post("/feeds", feeds::store);
    route.get("/feeds/{feed}/edit", feeds::edit);
    route.put("/feeds/{feed}", feeds::update);
    route.delete("/feeds/{feed}", feeds::destroy);
    route.post("/feeds/{feed}/script-preview", script_previews::store);
    route.post("/feeds/{feed}/script-trial", script_trials::store);
    route.post("/feeds/{feed}/pause", pauses::store);
    route.delete("/feeds/{feed}/pause", pauses::destroy);
    route.post("/refreshes", refreshes::store);

    route.post("/update-checks", update_checks::store);
    route.post("/updates", updates::store);

    route.get("/pulse", pulse::show);
    route.get("/watchlist", watchlist::show);
    route.post("/watchlist", watchlist::store);

    route.fallback(async || laravel::abort(404));
}
