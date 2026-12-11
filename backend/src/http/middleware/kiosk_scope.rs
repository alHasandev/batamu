use laravel::http::{Next, middleware};
use laravel::prelude::*;
use laravel::str::Uuid;
use serde::{Deserialize, Serialize};

use crate::http::middleware::agency_scope::ScopedAgency;
use crate::models::{Agency, Location};

pub const KIOSK_SESSION_KEY: &str = "kiosk.context";

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct KioskSessionContext {
    pub agency_id: Uuid,
    pub location_id: Uuid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScopedKiosk {
    pub agency_id: Uuid,
    pub location_id: Uuid,
}

#[middleware]
pub async fn kiosk_scope(mut request: Request, next: Next) -> laravel::Result<Response> {
    let session = request.session()?;
    let Some(ctx) = session.get::<KioskSessionContext>(KIOSK_SESSION_KEY) else {
        laravel::abort!(401, "Sesi Mode Kiosk belum dibuka dengan PIN Lokasi.");
    };

    let active_agency = Agency::query()
        .filter(Agency::id.eq(ctx.agency_id) & Agency::is_active.eq(true))
        .exists()
        .await?;

    if !active_agency {
        laravel::abort!(403, "OPD untuk Mode Kiosk ini sedang tidak aktif.");
    }

    let active_location = Location::query()
        .filter(Location::id.eq(ctx.location_id) & Location::agency_id.eq(ctx.agency_id) & Location::is_active.eq(true))
        .exists()
        .await?;

    if !active_location {
        laravel::abort!(403, "Lokasi Mode Kiosk sedang tidak aktif.");
    }

    request.extensions_mut().insert(ScopedKiosk {
        agency_id: ctx.agency_id,
        location_id: ctx.location_id,
    });
    request.extensions_mut().insert(ScopedAgency(ctx.agency_id));

    Ok(next.run(request).await)
}
