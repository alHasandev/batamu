use std::collections::HashMap;

use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::validation::{InvalidInput, Sometimes, ValidRequest};
use serde::Serialize;
use serde_json::json;

use crate::actions::audit::{AuditEntry, record_audit_log};
use crate::models::{Agency, AgencyPolicy, Department, Location, User, UserRole, Visit};

#[laravel::query]
pub struct ParentAgencyFilters {
    pub q: Option<String>,
    pub is_active: Option<bool>,
}

#[laravel::input]
#[validate(anyone)]
pub struct StoreParentAgencyInput {
    #[transform(lowercase)]
    #[validate(required, alpha_dash, ascii, max_length(100))]
    pub slug: String,
    #[validate(required, max_length(150))]
    pub name: String,
    #[validate(required, max_length(50))]
    pub short_name: String,
    pub letterhead_json: Option<serde_json::Value>,
    pub operating_hours_json: Option<serde_json::Value>,
    pub require_letter_for_group: Option<bool>,
    pub use_visitor_badge: Option<bool>,
    #[validate(min_value(1), max_value(3650))]
    pub pii_retention_days: Option<i32>,
    pub is_active: Option<bool>,
}

#[laravel::input]
#[validate(anyone)]
pub struct UpdateParentAgencyInput {
    #[transform(lowercase)]
    #[validate(required, alpha_dash, ascii, max_length(100))]
    pub slug: Sometimes<String>,
    #[validate(required, max_length(150))]
    pub name: Sometimes<String>,
    #[validate(required, max_length(50))]
    pub short_name: Sometimes<String>,
    pub require_letter_for_group: Sometimes<bool>,
    pub use_visitor_badge: Sometimes<bool>,
    #[validate(min_value(1), max_value(3650))]
    pub pii_retention_days: Sometimes<i32>,
    pub is_active: Sometimes<bool>,
}

#[derive(Serialize)]
pub struct ParentAgencyView {
    pub id: Uuid,
    pub slug: String,
    pub name: String,
    pub short_name: String,
    pub logo_object_key: Option<String>,
    pub require_letter_for_group: bool,
    pub use_visitor_badge: bool,
    pub pii_retention_days: i32,
    pub is_active: bool,
    pub department_count: i64,
    pub location_count: i64,
    pub admin_count: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Serialize)]
pub struct ParentAgencyAdminView {
    pub id: Uuid,
    pub agency_id: Option<Uuid>,
    pub nip: Option<String>,
    pub email: String,
    pub full_name: String,
    pub job_title: Option<String>,
    pub is_active: bool,
    pub created_at: Timestamp,
}

impl From<User> for ParentAgencyAdminView {
    fn from(user: User) -> Self {
        Self {
            id: user.id,
            agency_id: user.agency_id,
            nip: user.nip,
            email: user.email,
            full_name: user.full_name,
            job_title: user.job_title,
            is_active: user.is_active,
            created_at: user.created_at,
        }
    }
}

#[derive(Serialize)]
pub struct ParentAgencyListResponse {
    pub data: Vec<ParentAgencyView>,
}

#[derive(Serialize)]
pub struct ParentAgencyDetailResponse {
    pub data: ParentAgencyView,
    pub admins: Vec<ParentAgencyAdminView>,
}

#[derive(Serialize)]
pub struct ParentAgencyResponse {
    pub data: ParentAgencyView,
}

fn default_operating_hours() -> serde_json::Value {
    json!({
        "timezone": "Asia/Jakarta",
        "days": {
            "mon": { "open": "08:00", "close": "16:00" },
            "tue": { "open": "08:00", "close": "16:00" },
            "wed": { "open": "08:00", "close": "16:00" },
            "thu": { "open": "08:00", "close": "16:00" },
            "fri": { "open": "08:00", "close": "16:30" }
        }
    })
}

fn default_letterhead(name: &str) -> serde_json::Value {
    json!({
        "header_line_1": "PEMERINTAH DAERAH",
        "header_line_2": name.to_uppercase(),
        "address": "",
    })
}

async fn build_single_agency_view(agency: Agency) -> laravel::Result<ParentAgencyView> {
    let dept_count = Department::query()
        .filter(Department::agency_id.eq(agency.id))
        .count()
        .await?;
    let loc_count = Location::query()
        .filter(Location::agency_id.eq(agency.id))
        .count()
        .await?;
    let admin_count = User::query()
        .filter(User::agency_id.eq(Some(agency.id)) & User::role.eq(UserRole::AgencyAdmin))
        .count()
        .await?;

    Ok(ParentAgencyView {
        id: agency.id,
        slug: agency.slug,
        name: agency.name,
        short_name: agency.short_name,
        logo_object_key: agency.logo_object_key,
        require_letter_for_group: agency.require_letter_for_group,
        use_visitor_badge: agency.use_visitor_badge,
        pii_retention_days: agency.pii_retention_days,
        is_active: agency.is_active,
        department_count: i64::try_from(dept_count).unwrap_or(0),
        location_count: i64::try_from(loc_count).unwrap_or(0),
        admin_count: i64::try_from(admin_count).unwrap_or(0),
        created_at: agency.created_at,
        updated_at: agency.updated_at,
    })
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(filters): Query<ParentAgencyFilters>,
) -> laravel::Result<Json<ParentAgencyListResponse>> {
    user.authorize(AgencyPolicy::view_any, ()).await?;

    let search = filters.q.as_deref().map(str::trim).filter(|val| !val.is_empty());

    let agencies = Agency::query()
        .when_some(filters.is_active, |q, active| q.filter(Agency::is_active.eq(active)))
        .when_some(search, |q, term| {
            q.filter(Agency::name.contains(term) | Agency::short_name.contains(term) | Agency::slug.contains(term))
        })
        .order_by(Agency::name.asc())
        .get()
        .await?;

    let mut dept_counts: HashMap<Uuid, i64> = HashMap::new();
    for dept in Department::query().get().await? {
        *dept_counts.entry(dept.agency_id).or_insert(0) += 1;
    }
    let mut loc_counts: HashMap<Uuid, i64> = HashMap::new();
    for loc in Location::query().get().await? {
        *loc_counts.entry(loc.agency_id).or_insert(0) += 1;
    }
    let mut admin_counts: HashMap<Uuid, i64> = HashMap::new();
    for admin in User::query()
        .filter(User::agency_id.is_not_null() & User::role.eq(UserRole::AgencyAdmin))
        .get()
        .await?
    {
        if let Some(agency_id) = admin.agency_id {
            *admin_counts.entry(agency_id).or_insert(0) += 1;
        }
    }

    let data = agencies
        .into_iter()
        .map(|ag| ParentAgencyView {
            department_count: *dept_counts.get(&ag.id).unwrap_or(&0),
            location_count: *loc_counts.get(&ag.id).unwrap_or(&0),
            admin_count: *admin_counts.get(&ag.id).unwrap_or(&0),
            id: ag.id,
            slug: ag.slug,
            name: ag.name,
            short_name: ag.short_name,
            logo_object_key: ag.logo_object_key,
            require_letter_for_group: ag.require_letter_for_group,
            use_visitor_badge: ag.use_visitor_badge,
            pii_retention_days: ag.pii_retention_days,
            is_active: ag.is_active,
            created_at: ag.created_at,
            updated_at: ag.updated_at,
        })
        .collect();

    Ok(Json(ParentAgencyListResponse { data }))
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    Params(agency_id): Params<Uuid>,
) -> laravel::Result<Json<ParentAgencyDetailResponse>> {
    let agency = Agency::find(agency_id).await?.or_abort(404)?;
    user.authorize(AgencyPolicy::view, &agency).await?;

    let admins = User::query()
        .filter(User::agency_id.eq(Some(agency.id)) & User::role.eq(UserRole::AgencyAdmin))
        .order_by(User::full_name.asc())
        .get()
        .await?
        .into_iter()
        .map(ParentAgencyAdminView::from)
        .collect();

    Ok(Json(ParentAgencyDetailResponse {
        data: build_single_agency_view(agency).await?,
        admins,
    }))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    input: ValidRequest<StoreParentAgencyInput>,
) -> laravel::Result<laravel::http::Created<ParentAgencyResponse>> {
    user.authorize(AgencyPolicy::create, ()).await?;
    let (form, req) = input.into_parts();

    let clean_slug = form.slug.trim().to_lowercase();
    let clean_name = form.name.trim().to_owned();
    let clean_short_name = form.short_name.trim().to_owned();

    if clean_name.is_empty() {
        return Err(InvalidInput::new().with("name", "Nama OPD wajib diisi.").into());
    }
    if clean_short_name.is_empty() {
        return Err(InvalidInput::new()
            .with("short_name", "Nama singkat OPD wajib diisi.")
            .into());
    }

    let duplicate_slug = Agency::query().filter(Agency::slug.eq(&clean_slug)).exists().await?;
    if duplicate_slug {
        return Err(InvalidInput::new()
            .with("slug", "Slug OPD sudah digunakan oleh instansi lain.")
            .into());
    }

    let letterhead = form.letterhead_json.unwrap_or_else(|| default_letterhead(&clean_name));
    let operating_hours = form.operating_hours_json.unwrap_or_else(default_operating_hours);
    if !letterhead.is_object() {
        return Err(InvalidInput::new()
            .with("letterhead_json", "Kop surat OPD harus berupa objek JSON.")
            .into());
    }
    if !operating_hours.is_object() {
        return Err(InvalidInput::new()
            .with("operating_hours_json", "Jam operasional OPD harus berupa objek JSON.")
            .into());
    }

    let require_letter_for_group = form.require_letter_for_group.unwrap_or(true);
    let use_visitor_badge = form.use_visitor_badge.unwrap_or(true);
    let pii_retention_days = form.pii_retention_days.unwrap_or(365);
    let is_active = form.is_active.unwrap_or(true);

    let agency = db::transaction(async |_| {
        let agency = create!(Agency {
            slug: clean_slug.clone(),
            name: clean_name.clone(),
            short_name: clean_short_name.clone(),
            logo_object_key: None::<String>,
            letterhead_json: letterhead,
            operating_hours_json: operating_hours,
            require_letter_for_group,
            use_visitor_badge,
            pii_retention_days,
            is_active,
        })
        .await?;

        record_audit_log(AuditEntry::from_request(
            Some(&req),
            Some(agency.id),
            Some(user.id),
            "agency.created",
            "agency",
            Some(agency.id),
            json!({
                "slug": clean_slug,
                "name": clean_name,
                "short_name": clean_short_name,
                "is_active": is_active,
            }),
        ))
        .await?;

        Ok::<_, laravel::Error>(agency)
    })
    .await?;

    Ok(laravel::http::Created(ParentAgencyResponse {
        data: build_single_agency_view(agency).await?,
    }))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    Params(agency_id): Params<Uuid>,
    input: ValidRequest<UpdateParentAgencyInput>,
) -> laravel::Result<Json<ParentAgencyResponse>> {
    let mut agency = Agency::find(agency_id).await?.or_abort(404)?;
    user.authorize(AgencyPolicy::update, &agency).await?;

    let (form, req) = input.into_parts();

    let next_slug = match form.slug {
        Sometimes::Present(v) => v.trim().to_lowercase(),
        Sometimes::Missing => agency.slug.clone(),
    };
    let duplicate_slug = Agency::query()
        .filter(Agency::slug.eq(&next_slug) & Agency::id.ne(agency.id))
        .exists()
        .await?;
    if duplicate_slug {
        return Err(InvalidInput::new()
            .with("slug", "Slug OPD sudah digunakan oleh instansi lain.")
            .into());
    }

    let next_name = match form.name {
        Sometimes::Present(v) => {
            let trimmed = v.trim().to_owned();
            if trimmed.is_empty() {
                return Err(InvalidInput::new().with("name", "Nama OPD wajib diisi.").into());
            }
            trimmed
        }
        Sometimes::Missing => agency.name.clone(),
    };

    let next_short_name = match form.short_name {
        Sometimes::Present(v) => {
            let trimmed = v.trim().to_owned();
            if trimmed.is_empty() {
                return Err(InvalidInput::new()
                    .with("short_name", "Nama singkat OPD wajib diisi.")
                    .into());
            }
            trimmed
        }
        Sometimes::Missing => agency.short_name.clone(),
    };

    let next_require_letter = match form.require_letter_for_group {
        Sometimes::Present(v) => v,
        Sometimes::Missing => agency.require_letter_for_group,
    };
    let next_use_badge = match form.use_visitor_badge {
        Sometimes::Present(v) => v,
        Sometimes::Missing => agency.use_visitor_badge,
    };
    let next_retention = match form.pii_retention_days {
        Sometimes::Present(v) => v,
        Sometimes::Missing => agency.pii_retention_days,
    };
    let next_active = match form.is_active {
        Sometimes::Present(v) => v,
        Sometimes::Missing => agency.is_active,
    };

    db::transaction(async |_| {
        update!(agency {
            slug: next_slug.clone(),
            name: next_name.clone(),
            short_name: next_short_name.clone(),
            require_letter_for_group: next_require_letter,
            use_visitor_badge: next_use_badge,
            pii_retention_days: next_retention,
            is_active: next_active,
        })
        .await?;

        record_audit_log(AuditEntry::from_request(
            Some(&req),
            Some(agency.id),
            Some(user.id),
            "agency.updated",
            "agency",
            Some(agency.id),
            json!({
                "slug": next_slug,
                "name": next_name,
                "short_name": next_short_name,
                "is_active": next_active,
            }),
        ))
        .await?;

        Ok::<_, laravel::Error>(())
    })
    .await?;

    Ok(Json(ParentAgencyResponse {
        data: build_single_agency_view(agency).await?,
    }))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params(agency_id): Params<Uuid>,
    request: Request,
) -> laravel::Result<Json<serde_json::Value>> {
    let agency = Agency::find(agency_id).await?.or_abort(404)?;
    user.authorize(AgencyPolicy::delete, &agency).await?;

    let has_visits = Visit::query().filter(Visit::agency_id.eq(agency.id)).exists().await?;
    let has_users = User::query()
        .filter(User::agency_id.eq(Some(agency.id)))
        .exists()
        .await?;
    let has_depts = Department::query()
        .filter(Department::agency_id.eq(agency.id))
        .exists()
        .await?;
    let has_locs = Location::query()
        .filter(Location::agency_id.eq(agency.id))
        .exists()
        .await?;

    if has_visits || has_users || has_depts || has_locs {
        laravel::abort!(
            409,
            "OPD memiliki unit kerja, lokasi, pegawai, atau riwayat kunjungan terkait. Nonaktifkan status OPD sebagai gantinya."
        );
    }

    let id = agency.id;
    let slug = agency.slug.clone();
    db::transaction(async |_| {
        agency.delete().await?;
        record_audit_log(AuditEntry::from_request(
            Some(&request),
            None,
            Some(user.id),
            "agency.deleted",
            "agency",
            Some(id),
            json!({ "slug": slug }),
        ))
        .await?;
        Ok::<_, laravel::Error>(())
    })
    .await?;

    Ok(Json(json!({ "message": "OPD berhasil dihapus." })))
}
