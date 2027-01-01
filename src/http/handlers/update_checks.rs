use laravel::prelude::*;

use super::notify;
use crate::actions::updates::{self, Version};

/// Looks for a newer release now instead of waiting for the daily check.
pub async fn store() -> laravel::Result<Redirect> {
    match updates::check().await? {
        Ok(Some(version)) => notify("info", format!("Version {version} is available."))?,
        Ok(None) => notify("success", format!("{} is the latest version.", Version::running()))?,
        Err(error) => notify("failure", error.to_string())?,
    }

    Ok(Redirect::back())
}
