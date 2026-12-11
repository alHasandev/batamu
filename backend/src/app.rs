use std::sync::Arc;

use laravel::Application;
use laravel::cookie::EncryptCookies;
use laravel::foundation::ApplicationBuilder;
use laravel::http::middleware::PreventRequestForgery;
use laravel::model;
use laravel::session::StartSession;

use crate::config::mail::SmtpSettings;
use crate::config::services::{ReverseProxy, WhatsApp};
use crate::models::User;
use crate::routes;
use crate::services::smtp_mail::SmtpTransport;
use crate::services::whatsapp::{StubWhatsAppDriver, WhatsAppDriver};

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_services(|app| {
            app.mail().extend("smtp", async |_app, definition| {
                let settings = definition.settings::<SmtpSettings>()?;
                SmtpTransport::from_settings(settings)
            });

            app.singleton_as(async |app| {
                let driver_name = app.config().section::<WhatsApp>().driver.trim().to_ascii_lowercase();
                match driver_name.as_str() {
                    "" | "stub" => Ok(Arc::new(StubWhatsAppDriver) as Arc<dyn WhatsAppDriver>),
                    other => Err(laravel::abort_with(
                        500,
                        format!("Driver WhatsApp '{other}' hanya tersedia mulai Fase 2 (gunakan 'stub' di Fase 1)."),
                    )),
                }
            });
        })
        .with_middleware(|middleware, config| {
            let proxy = config.section::<ReverseProxy>();
            if !proxy.trusted_proxies.is_empty()
                && let Err(err) = middleware.try_trust_proxies(&proxy.trusted_proxies)
            {
                tracing::warn!(%err, "TRUSTED_PROXIES tidak valid; header X-Forwarded-* diabaikan.");
            }
            if !proxy.trusted_hosts.is_empty() {
                middleware.trust_hosts(proxy.trusted_hosts.clone());
            }

            middleware.api(|api| {
                api.append(EncryptCookies::default())
                    .append(StartSession)
                    .append(PreventRequestForgery::default());
            });
        })
        .with_routing(|routing, _| {
            routing
                .api(routes::api::routes)
                .api_prefix("/api/v1")
                .channels(routes::channels::routes)
                .health("/up");
        })
}

pub fn create() -> Application {
    configure().create()
}
