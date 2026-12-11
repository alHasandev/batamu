use laravel::hash::{self, Password};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::str::Uuid;
use laravel::validation::{InvalidInput, ValidRequest};
use serde::Serialize;
use serde_json::json;

use crate::actions::audit::{AuditEntry, record_audit_log};
use crate::http::handlers::public::{PublicAgencySummary, PublicDepartmentItem, PublicHostItem, PublicLocationItem};
use crate::http::middleware::kiosk_scope::{KIOSK_SESSION_KEY, KioskSessionContext};
use crate::models::{Agency, Department, Location, User, UserRole};

#[laravel::input]
#[validate(anyone)]
pub struct UnlockKioskInput {
    #[validate(required)]
    pub location_id: Uuid,
    #[validate(required)]
    pub pin: Password,
}

#[derive(Serialize)]
pub struct KioskUnlockResponse {
    pub agency: PublicAgencySummary,
    pub location: PublicLocationItem,
    pub departments: Vec<PublicDepartmentItem>,
    pub hosts: Vec<PublicHostItem>,
}

pub async fn store(input: ValidRequest<UnlockKioskInput>) -> laravel::Result<Json<KioskUnlockResponse>> {
    let limit = Limit::per_minute(5);
    let key = format!("kiosk_unlock:{}|{}", input.location_id, input.request().ip());

    rate_limit::check(&key, limit).await??;

    let Some(location) = Location::query()
        .filter(Location::id.eq(input.location_id) & Location::is_active.eq(true))
        .first()
        .await?
    else {
        rate_limit::hit(&key, limit).await?;
        return Err(InvalidInput::new()
            .with("pin", "PIN Kiosk atau Lokasi tidak valid.")
            .into());
    };

    let Some(agency) = Agency::query()
        .filter(Agency::id.eq(location.agency_id) & Agency::is_active.eq(true))
        .first()
        .await?
    else {
        rate_limit::hit(&key, limit).await?;
        return Err(InvalidInput::new()
            .with("pin", "PIN Kiosk atau Lokasi tidak valid.")
            .into());
    };

    let Some(pin_hash) = location.kiosk_pin_hash.as_deref() else {
        rate_limit::hit(&key, limit).await?;
        return Err(InvalidInput::new()
            .with("pin", "PIN Kiosk belum diatur untuk lokasi ini.")
            .into());
    };

    if !hash::check(&input.pin, pin_hash).await {
        rate_limit::hit(&key, limit).await?;
        return Err(InvalidInput::new()
            .with("pin", "PIN Kiosk yang dimasukkan tidak sesuai.")
            .into());
    }

    rate_limit::clear(&key).await?;

    let ctx = KioskSessionContext {
        agency_id: agency.id,
        location_id: location.id,
    };

    let session = input.request().session()?;
    session.regenerate()?;
    session.put(KIOSK_SESSION_KEY, ctx);

    record_audit_log(AuditEntry::from_request(
        Some(input.request()),
        Some(agency.id),
        None,
        "kiosk.unlocked",
        "location",
        Some(location.id),
        json!({ "location_name": location.name }),
    ))
    .await?;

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
