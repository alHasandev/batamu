use laravel::prelude::*;
use serde_json::json;

use crate::actions::audit::{AuditEntry, record_audit_log};
use crate::http::handlers::kiosk::unlocks::KioskUnlockResponse;
use crate::http::handlers::public::{PublicAgencySummary, PublicDepartmentItem, PublicHostItem, PublicLocationItem};
use crate::http::middleware::kiosk_scope::{KIOSK_SESSION_KEY, ScopedKiosk};
use crate::models::{Agency, Department, Location, User, UserRole};

pub async fn show(request: Request) -> laravel::Result<Json<KioskUnlockResponse>> {
    let scoped = *request.extension::<ScopedKiosk>().or_abort(401)?;

    let agency = Agency::query()
        .filter(Agency::id.eq(scoped.agency_id) & Agency::is_active.eq(true))
        .first()
        .await?
        .or_abort(404)?;

    let location = Location::query()
        .filter(
            Location::id.eq(scoped.location_id)
                & Location::agency_id.eq(scoped.agency_id)
                & Location::is_active.eq(true),
        )
        .first()
        .await?
        .or_abort(404)?;

    let departments = Department::query()
        .filter(Department::agency_id.eq(agency.id) & Department::is_active.eq(true))
        .order_by(Department::name.asc())
        .get()
        .await?
        .into_iter()
        .map(PublicDepartmentItem::from)
        .collect();

    let hosts = User::query()
        .filter(
            User::agency_id.eq(Some(agency.id))
                & User::is_active.eq(true)
                & User::role.is_in([UserRole::ApproverHost, UserRole::AgencyAdmin]),
        )
        .order_by(User::full_name.asc())
        .get()
        .await?
        .into_iter()
        .map(PublicHostItem::from)
        .collect();

    Ok(Json(KioskUnlockResponse {
        agency: PublicAgencySummary::from(agency),
        location: PublicLocationItem::from(location),
        departments,
        hosts,
    }))
}

pub async fn destroy(request: Request) -> laravel::Result<Json<serde_json::Value>> {
    let scoped = *request.extension::<ScopedKiosk>().or_abort(401)?;

    let session = request.session()?;
    session.forget(KIOSK_SESSION_KEY);

    record_audit_log(AuditEntry::from_request(
        Some(&request),
        Some(scoped.agency_id),
        None,
        "kiosk.locked",
        "location",
        Some(scoped.location_id),
        json!({}),
    ))
    .await?;

    Ok(Json(json!({ "message": "Sesi Mode Kiosk berhasil dikunci kembali." })))
}
