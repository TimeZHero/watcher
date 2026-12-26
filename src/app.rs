use laravel::foundation::ApplicationBuilder;
use laravel::prelude::*;
use laravel::{Application, inertia};

use crate::actions;
use crate::http::middleware::{HandleInertiaRequests, content_security_policy};
use crate::routes;
use crate::standalone;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_ticks(|ticks, _| {
            ticks
                .every(10.minutes(), actions::feeds::refresh_due)
                .name("refresh-due-feeds")
                .immediately()
                .when(|host| host.is_server());
        })
        .with_routing(|routing, _| {
            routing.web(routes::web::routes).health("/up");
        })
        .with_middleware(|middleware, _| {
            // Only the development container sits behind a proxy. A release binary answers the browser
            // directly: trusting forwarded headers there would let a page pick the host that is checked
            if !standalone::is_standalone() {
                middleware.trust_proxies(["*"]);
            }
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests))
                    .append(content_security_policy);
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
