use laravel::foundation::ApplicationBuilder;
use laravel::{Application, inertia, model};

use crate::config::mail::Smtp;
use crate::http::middleware::{HandleInertiaRequests, example_middleware};
use crate::models::User;
use crate::routes;
use crate::smtp::{self, SmtpTransport};

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .channels(routes::channels::routes)
                .health("/up");
        })
        .with_services(|app| {
            app.mail().extend(smtp::MAILER, async |app, _mailer| {
                Ok(SmtpTransport::new(app.config().section::<Smtp>()))
            });
        })
        .with_middleware(|middleware, _| {
            // Containers are only reachable through the proxy
            middleware.trust_proxies(["*"]);
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests))
                    .append(example_middleware);
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
