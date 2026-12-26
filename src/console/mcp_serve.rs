use laravel::console::command;

use crate::mcp;

/// Serve the feeds to an agent over MCP on standard input and output.
#[command("mcp:serve")]
async fn serve_mcp() -> laravel::Result<()> {
    mcp::serve().await
}
