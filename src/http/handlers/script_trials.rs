use laravel::prelude::*;

use crate::actions::{self, feeds::NOT_STORED};
use crate::models::Feed;
use crate::support::feed_script::{self, ScriptFeed, Shown, Trial, Typing};

#[laravel::input]
#[validate(anyone)]
pub struct TryScript {
    #[validate(max_length(20000))]
    script: Option<String>,
    /// The part of the script being written, evaluated on its own.
    #[validate(max_length(20000))]
    expression: Option<String>,
    /// What stands before the dot being completed.
    #[validate(max_length(20000))]
    receiver: Option<String>,
}

/// What an unsaved script does to the feed's sample entry. Called while typing: it makes no request and stores nothing.
pub async fn store(feed: Feed, Valid(input): Valid<TryScript>) -> laravel::Result<Json<Option<Trial>>> {
    let typing = Typing {
        script: input.script.as_deref().unwrap_or_default(),
        expression: input.expression.as_deref(),
        receiver: input.receiver.as_deref(),
    };
    let trial = actions::feeds::sample(&feed).await?.map(|sample| {
        let trial = feed_script::attempt(&typing, &ScriptFeed::from(&feed), sample.item);

        if sample.is_stored_entry {
            without_guesses(trial, &typing)
        } else {
            trial
        }
    });
    tracing::debug!(feed = feed.id, has_sample = trial.is_some(), "script tried");

    Ok(Json(trial))
}

/// Says that a value is not known yet instead of showing the default that stands in for it.
fn without_guesses(mut trial: Trial, typing: &Typing<'_>) -> Trial {
    const UNKNOWN: &str = "known after the next refresh";

    if typing
        .expression
        .is_some_and(|expression| NOT_STORED.iter().any(|name| expression.starts_with(name)))
    {
        trial.expression = Some(Shown::Value(UNKNOWN.to_owned()));
    }
    for completion in &mut trial.completions {
        let name = format!("{}.{}", typing.receiver.unwrap_or_default(), completion.name);
        if NOT_STORED.contains(&name.as_str()) {
            completion.value = Some(UNKNOWN.to_owned());
        }
    }

    trial
}
