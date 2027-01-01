use laravel::prelude::*;
use serde::Serialize;

use crate::actions;

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// The version the server comes back as, moments after this answer.
    Version(String),
    Error(String),
}

/// Installs the newest release and restarts. The page waits for the new version to answer `/pulse`.
pub async fn store() -> laravel::Result<Json<Outcome>> {
    Ok(Json(match actions::updates::install().await? {
        Ok(version) => Outcome::Version(version.to_string()),
        Err(error) => Outcome::Error(error.to_string()),
    }))
}
