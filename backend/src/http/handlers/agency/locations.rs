use laravel::db;
use laravel::hash::{self, Password};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::validation::{InvalidInput, Sometimes, ValidRequest};
use serde::Serialize;
use serde_json::json;

use crate::actions::audit::{AuditEntry, record_audit_log};
use crate::http::middleware::agency_scope::ScopedAgency;
use crate::models::{Location, LocationPolicy, User, Visit};

#[laravel::query]
pub struct LocationFilters {
    pub active_only: Option<bool>,
}

#[laravel::input]
#[validate(anyone)]
pub struct StoreLocationInput {
    #[validate(required, max_length(150))]
    pub name: String,
    #[validate(max_length(500))]
    pub address: Option<String>,
    pub kiosk_pin: Option<Password>,
    pub is_active: Option<bool>,
}

#[laravel::input]
#[validate(anyone)]
pub struct UpdateLocationInput {
    #[validate(required, max_length(150))]
    pub name: Sometimes<String>,
    #[validate(max_length(500))]
    pub address: Sometimes<Option<String>>,
    pub kiosk_pin: Sometimes<Option<Password>>,
    pub clear_kiosk_pin: Option<bool>,
    pub is_active: Sometimes<bool>,
}

#[derive(Serialize)]
pub struct LocationView {
    pub id: Uuid,
    pub agency_id: Uuid,
    pub name: String,
    pub address: Option<String>,
    pub has_kiosk_pin: bool,
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl From<Location> for LocationView {
    fn from(loc: Location) -> Self {
        Self {
            id: loc.id,
            agency_id: loc.agency_id,
            name: loc.name,
            address: loc.address,
            has_kiosk_pin: loc.kiosk_pin_hash.is_some(),
            is_active: loc.is_active,
            created_at: loc.created_at,
            updated_at: loc.updated_at,
        }
    }
}

#[derive(Serialize)]
pub struct LocationListResponse {
    pub data: Vec<LocationView>,
}

#[derive(Serialize)]
pub struct LocationResponse {
    pub data: LocationView,
}

async fn hash_kiosk_pin(pin: &Password) -> laravel::Result<String> {
    let clean = pin.as_str().trim();
    let len = clean.chars().count();
    if !(4..=12).contains(&len) {
        return Err(InvalidInput::new()
            .with("kiosk_pin", "PIN Kiosk harus terdiri dari 4 hingga 12 karakter.")
            .into());
    }
    let hashed = hash::make(clean).await?;
    Ok(hashed.as_str().to_owned())
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(filters): Query<LocationFilters>,
    request: Request,
) -> laravel::Result<Json<LocationListResponse>> {
    user.authorize(LocationPolicy::view_any, ()).await?;
    let scoped = request.extension::<ScopedAgency>().or_abort(403)?;

    let locations = Location::query()
        .filter(Location::agency_id.eq(scoped.0))
        .when(filters.active_only.unwrap_or(false), |q| {
            q.filter(Location::is_active.eq(true))
        })
        .order_by(Location::name.asc())
        .get()
        .await?;

    let data = locations.into_iter().map(LocationView::from).collect();
    Ok(Json(LocationListResponse { data }))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    input: ValidRequest<StoreLocationInput>,
) -> laravel::Result<laravel::http::Created<LocationResponse>> {
    user.authorize(LocationPolicy::create, ()).await?;
    let scoped_id = input.request().extension::<ScopedAgency>().or_abort(403)?.0;
    let (form, req) = input.into_parts();

    let clean_name = form.name.trim().to_owned();
    if clean_name.is_empty() {
        return Err(InvalidInput::new().with("name", "Nama Lokasi wajib diisi.").into());
    }

    let duplicate = Location::query()
        .filter(Location::agency_id.eq(scoped_id) & Location::name.eq(&clean_name))
        .exists()
        .await?;
    if duplicate {
        return Err(InvalidInput::new()
            .with("name", "Nama Lokasi sudah terdaftar pada OPD ini.")
            .into());
    }

    let pin_hash = match form.kiosk_pin {
        Some(ref pin) if !pin.as_str().trim().is_empty() => Some(hash_kiosk_pin(pin).await?),
        _ => None,
    };
    let has_kiosk_pin = pin_hash.is_some();
    let clean_address = form.address.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
    let is_active = form.is_active.unwrap_or(true);

    let loc = db::transaction(async |_| {
        let loc = create!(Location {
            agency_id: scoped_id,
            name: clean_name.clone(),
            address: clean_address,
            kiosk_pin_hash: pin_hash,
            is_active,
        })
        .await?;

        record_audit_log(AuditEntry::from_request(
            Some(&req),
            Some(scoped_id),
            Some(user.id),
            "location.created",
            "location",
            Some(loc.id),
            json!({ "name": clean_name, "has_kiosk_pin": has_kiosk_pin, "is_active": is_active }),
        ))
        .await?;

        Ok::<_, laravel::Error>(loc)
    })
    .await?;

    Ok(laravel::http::Created(LocationResponse {
        data: LocationView::from(loc),
    }))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    Params(location_id): Params<Uuid>,
    input: ValidRequest<UpdateLocationInput>,
) -> laravel::Result<Json<LocationResponse>> {
    let scoped_id = input.request().extension::<ScopedAgency>().or_abort(403)?.0;
    let mut loc = Location::find(location_id).await?.or_abort(404)?;
    user.authorize(LocationPolicy::update, &loc).await?;
    laravel::abort_if(loc.agency_id != scoped_id, 404)?;

    let (form, req) = input.into_parts();

    let next_name = match form.name {
        Sometimes::Present(v) => {
            let trimmed = v.trim().to_owned();
            if trimmed.is_empty() {
                return Err(InvalidInput::new().with("name", "Nama Lokasi wajib diisi.").into());
            }
            trimmed
        }
        Sometimes::Missing => loc.name.clone(),
    };

    let duplicate = Location::query()
        .filter(Location::agency_id.eq(scoped_id) & Location::name.eq(&next_name) & Location::id.ne(loc.id))
        .exists()
        .await?;
    if duplicate {
        return Err(InvalidInput::new()
            .with("name", "Nama Lokasi sudah terdaftar pada OPD ini.")
            .into());
    }

    let next_address = match form.address {
        Sometimes::Present(opt) => opt.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty()),
        Sometimes::Missing => loc.address.clone(),
    };
    let next_is_active = match form.is_active {
        Sometimes::Present(active) => active,
        Sometimes::Missing => loc.is_active,
    };

    let mut pin_updated = false;
    let next_pin_hash = if form.clear_kiosk_pin.unwrap_or(false) {
        pin_updated = true;
        None
    } else {
        match form.kiosk_pin {
            Sometimes::Present(Some(ref pin)) if !pin.as_str().trim().is_empty() => {
                pin_updated = true;
                Some(hash_kiosk_pin(pin).await?)
            }
            Sometimes::Present(None) => {
                pin_updated = true;
                None
            }
            _ => loc.kiosk_pin_hash.clone(),
        }
    };

    db::transaction(async |_| {
        update!(loc {
            name: next_name.clone(),
            address: next_address,
            kiosk_pin_hash: next_pin_hash,
            is_active: next_is_active,
        })
        .await?;

        record_audit_log(AuditEntry::from_request(
            Some(&req),
            Some(scoped_id),
            Some(user.id),
            "location.updated",
            "location",
            Some(loc.id),
            json!({ "name": next_name, "pin_updated": pin_updated, "is_active": next_is_active }),
        ))
        .await?;

        Ok::<_, laravel::Error>(())
    })
    .await?;

    Ok(Json(LocationResponse {
        data: LocationView::from(loc),
    }))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params(location_id): Params<Uuid>,
    request: Request,
) -> laravel::Result<Json<serde_json::Value>> {
    let scoped = request.extension::<ScopedAgency>().or_abort(403)?;
    let loc = Location::find(location_id).await?.or_abort(404)?;
    user.authorize(LocationPolicy::delete, &loc).await?;
    laravel::abort_if(loc.agency_id != scoped.0, 404)?;

    let has_visits = Visit::query()
        .filter(Visit::agency_id.eq(scoped.0) & Visit::location_id.eq(Some(loc.id)))
        .exists()
        .await?;
    if has_visits {
        laravel::abort!(
            409,
            "Lokasi masih digunakan pada riwayat kunjungan. Nonaktifkan status lokasi sebagai gantinya."
        );
    }

    let id = loc.id;
    let name = loc.name.clone();
    db::transaction(async |_| {
        loc.delete().await?;
        record_audit_log(AuditEntry::from_request(
            Some(&request),
            Some(scoped.0),
            Some(user.id),
            "location.deleted",
            "location",
            Some(id),
            json!({ "name": name }),
        ))
        .await?;
        Ok::<_, laravel::Error>(())
    })
    .await?;

    Ok(Json(json!({ "message": "Lokasi berhasil dihapus." })))
}
