mod handle_inertia_requests;

use laravel::http::{Next, middleware};
use laravel::prelude::*;

pub use handle_inertia_requests::HandleInertiaRequests;

const CONTENT_SECURITY_POLICY: &str = "default-src 'self'; img-src 'self' https: data:; object-src 'none'; \
     base-uri 'self'; form-action 'self'; frame-ancestors 'self'";

/// Feed content is third-party HTML: even after sanitizing, a page may only run the app's own bundled script and load no frames.
#[middleware]
pub async fn content_security_policy(request: Request, next: Next) -> Response {
    let response = next.run(request).await;

    // The framework's debug error page relies on inline styles and scripts
    if response.status().is_server_error() && laravel::config().app.debug {
        return response;
    }

    response
        .with_header("content-security-policy", CONTENT_SECURITY_POLICY)
        // Other sites never learn the page they were opened from, but the app itself must:
        // `Redirect::back` returns to the page named by the Referer header
        .with_header("referrer-policy", "same-origin")
}
