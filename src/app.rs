use laravel::foundation::ApplicationBuilder;
use laravel::prelude::*;
use laravel::{Application, inertia};

use crate::actions;
use crate::http::middleware::{HandleInertiaRequests, content_security_policy};
use crate::routes;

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
            // The container is only reachable through the proxy
            middleware.trust_proxies(["*"]);
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests))
                    .append(content_security_policy);
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
