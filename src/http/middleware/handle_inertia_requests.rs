use laravel::inertia::{self, Props, props};
use laravel::prelude::*;

use crate::actions::updates::{self, Version};

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, _request: &Request) -> laravel::Result<Props> {
        let update = updates::available().await?;

        Ok(props! {
            name => laravel::config().app.name.clone(),
            version => Version::running().to_string(),
            update => update.map(|version| version.to_string()),
        })
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}
