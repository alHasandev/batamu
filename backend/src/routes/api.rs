use laravel::auth::Authenticate;
use laravel::prelude::*;
use serde_json::json;

use crate::http::handlers::{agency, auth, health, kiosk, notification_reads, notifications, parent, public};
use crate::http::middleware::agency_scope::{agency_scope, ensure_active_user, parent_scope};
use crate::http::middleware::kiosk_scope::kiosk_scope;

pub fn routes(route: &mut Router) {
    route.get("/health", health::show);
    route.get("/badge-print/{token}", agency::visit_badges::show);
    route.get("/version", async || Json(json!({ "laravel": laravel::VERSION })));

    route.prefix("/public").group(|route| {
        route.get("/agencies", public::agencies::index);
        route.get("/agencies/{slug}", public::agencies::show);
        route.get("/agencies/{slug}/logo", public::agencies::logo);
        route.post("/agencies/{slug}/visits", public::visits::store);
        route.get("/visits/{code}", public::visits::show);
        route.get("/visits/{code}/qr", public::visit_qr_passes::show);
        route.get("/visits/{code}/pass", public::visit_qr_passes::pass_html);
        route.post(
            "/visits/{code}/confirm-reschedule",
            public::visit_reschedule_confirmations::store,
        );
        route.post("/visits/{code}/cancel", public::visit_cancellations::store);
        route.post("/visits/{code}/survey", public::visit_surveys::store);
        route.post("/sso/autofill-consume", auth::sso::consume_autofill);
    });

    route.prefix("/kiosk").group(|route| {
        route.post("/unlock", kiosk::unlocks::store);

        route.middleware(kiosk_scope).group(|route| {
            route.get("/session", kiosk::sessions::show);
            route.post("/lock", kiosk::sessions::destroy);
            route.post("/walk-in", kiosk::walk_ins::store);
            route.post("/scan", kiosk::scans::store);
        });
    });

    route.prefix("/auth").group(|route| {
        route.get("/csrf", auth::csrf::show);
        route.post("/login", auth::sessions::store);
        route.get("/sso/providers", auth::sso::providers);
        route.get("/sso/banjarmasin-pintar/redirect", auth::sso::redirect);
        route.get("/sso/banjarmasin-pintar/callback", auth::sso::callback);

        route.middleware(Authenticate).group(|route| {
            route.post("/logout", auth::sessions::destroy);

            route.middleware(ensure_active_user).group(|route| {
                route.get("/me", auth::sessions::show);
                route.post("/change-password", auth::passwords::update);
            });
        });
    });

    route
        .prefix("/agency")
        .middleware(Authenticate)
        .middleware(agency_scope)
        .group(|route| {
            route.get("/visits", agency::visits::index);
            route.post("/visits/walk-in", agency::visit_walk_ins::store);
            route.get("/visits/{visit}", agency::visits::show);
            route.post("/visits/{visit}/approve", agency::visit_approvals::store);
            route.post("/visits/{visit}/reject", agency::visit_rejections::store);
            route.post("/visits/{visit}/reschedule", agency::visit_reschedules::store);
            route.post("/visits/{visit}/delegate", agency::visit_delegations::store);
            route.patch("/visits/{visit}/protocol", agency::visit_protocols::update);
            route.post("/visits/{visit}/check-in", agency::visit_check_ins::store);
            route.post("/visits/{visit}/badge", agency::visit_badges::store);
            route.post("/visit-badges", agency::visit_badges::batch);
            route.post("/visits/{visit}/check-out", agency::visit_check_outs::store);
            route.post("/visits/{visit}/unmask-pii", agency::visit_pii_unmasks::store);
            route.post("/visits/{visit}/attachments/{kind}", agency::visit_attachments::store);
            route.get("/visits/{visit}/attachments/{kind}", agency::visit_attachments::show);
            route.get("/departments", agency::departments::index);
            route.post("/departments", agency::departments::store);
            route.put("/departments/{department}", agency::departments::update);
            route.patch("/departments/{department}", agency::departments::update);
            route.delete("/departments/{department}", agency::departments::destroy);
            route.get("/locations", agency::locations::index);
            route.post("/locations", agency::locations::store);
            route.put("/locations/{location}", agency::locations::update);
            route.patch("/locations/{location}", agency::locations::update);
            route.delete("/locations/{location}", agency::locations::destroy);
            route.get("/meeting-rooms", agency::meeting_rooms::index);
            route.get("/meeting-rooms/availability", agency::meeting_rooms::availability);
            route.post("/meeting-rooms", agency::meeting_rooms::store);
            route.put("/meeting-rooms/{room}", agency::meeting_rooms::update_room);
            route.patch("/meeting-rooms/{room}", agency::meeting_rooms::update_room);
            route.delete("/meeting-rooms/{room}", agency::meeting_rooms::destroy);
            route.get("/hosts", agency::hosts::index);
            route.get("/users", agency::users::index);
            route.post("/users", agency::users::store);
            route.put("/users/{user}", agency::users::update);
            route.patch("/users/{user}", agency::users::update);
            route.delete("/users/{user}", agency::users::destroy);
            route.get("/settings", agency::settings::show);
            route.put("/settings", agency::settings::update);
            route.patch("/settings", agency::settings::update);
            route.post("/settings/logo", agency::settings::upload_logo);
            route.get("/reports/summary", agency::reports::summary);
            route.get("/reports/ikm", agency::reports::ikm);
            route.get("/reports/logbook", agency::report_exports::logbook);
            route.get("/reports/export", agency::report_exports::show);
        });

    route
        .prefix("/notifications")
        .middleware(Authenticate)
        .middleware(agency_scope)
        .group(|route| {
            route.get("/", notifications::index);
            route.post("/{notification}/read", notification_reads::store);
        });

    route
        .prefix("/parent")
        .middleware(Authenticate)
        .middleware(parent_scope)
        .group(|route| {
            route.get("/agencies", parent::agencies::index);
            route.post("/agencies", parent::agencies::store);
            route.get("/agencies/{agency}", parent::agencies::show);
            route.put("/agencies/{agency}", parent::agencies::update);
            route.patch("/agencies/{agency}", parent::agencies::update);
            route.delete("/agencies/{agency}", parent::agencies::destroy);
            route.post("/agencies/{agency}/admin-user", parent::agency_admins::store);
            route.get("/reports/overview", parent::reports::overview);
            route.get("/reports/ikm", parent::reports::ikm);
            route.get("/audit-logs", parent::audit_logs::index);
        });
}
