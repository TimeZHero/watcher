use laravel::console::{Console, command};

use crate::actions;

/// Fetch every feed now instead of waiting until they are due.
#[command("feeds:refresh")]
async fn refresh_feeds(console: &mut Console) -> laravel::Result<()> {
    actions::feeds::refresh_all().await?;
    console.success("Every feed was refreshed.");

    Ok(())
}
