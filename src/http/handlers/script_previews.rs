use laravel::inertia;
use laravel::prelude::*;
use serde::Serialize;

use crate::actions;
use crate::models::Feed;
use crate::support::feed_credentials::Credentials;
use crate::support::feed_script::ScriptFeed;

#[laravel::input]
#[validate(anyone)]
pub struct PreviewScript {
    #[validate(max_length(20000))]
    script: Option<String>,
}

#[derive(Default, Serialize)]
struct Preview {
    kept: Vec<String>,
    discarded: Vec<String>,
    error: Option<String>,
}

/// Runs an unsaved script against what the feed serves right now, storing nothing.
/// The outcome travels as flash data to the edit page the request came from.
pub async fn store(feed: Feed, Valid(input): Valid<PreviewScript>) -> laravel::Result<Redirect> {
    let script = input.script.unwrap_or_default();

    let outcome = match Credentials::open_stored(feed.credentials.as_deref()) {
        Ok(credentials) => actions::feeds::preview(&ScriptFeed::from(&feed), credentials.as_ref(), &script).await,
        Err(error) => Err(error.to_string()),
    };
    let preview = match outcome {
        Ok(outcome) => Preview {
            kept: outcome.kept.into_iter().map(|item| item.title).collect(),
            discarded: outcome.discarded.into_iter().map(|item| item.title).collect(),
            error: None,
        },
        Err(message) => Preview {
            error: Some(message),
            ..Preview::default()
        },
    };
    tracing::info!(
        feed = feed.id,
        kept = preview.kept.len(),
        discarded = preview.discarded.len(),
        "script previewed"
    );
    inertia::flash("preview", preview)?;

    Ok(Redirect::to(format!("/feeds/{}/edit", feed.id)))
}
