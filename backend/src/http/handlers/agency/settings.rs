use laravel::db;
use laravel::http::UploadedFile;
use laravel::model::update;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::validation::{InvalidInput, Sometimes, ValidRequest};
use serde::Serialize;
use serde_json::json;

use crate::actions::audit::{AuditEntry, record_audit_log};
use crate::http::middleware::agency_scope::ScopedAgency;
use crate::models::{Agency, AgencyPolicy, User};
use crate::services::storage::{delete_if_present, store_agency_logo};

#[laravel::input]
#[validate(anyone)]
pub struct UpdateAgencySettingsInput {
    #[validate(required, max_length(150))]
    pub name: Sometimes<String>,
    #[validate(required, max_length(50))]
    pub short_name: Sometimes<String>,
    pub letterhead_json: Sometimes<serde_json::Value>,
    pub operating_hours_json: Sometimes<serde_json::Value>,
    pub require_letter_for_group: Sometimes<bool>,
    pub use_visitor_badge: Sometimes<bool>,
    #[validate(min_value(1), max_value(3650))]
    pub pii_retention_days: Sometimes<i32>,
}

#[laravel::input]
#[validate(anyone)]
pub struct UploadAgencyLogoInput {
    #[validate(required, file)]
    pub logo: UploadedFile,
}

#[derive(Serialize)]
pub struct AgencySettingsView {
    pub id: Uuid,
    pub slug: String,
    pub name: String,
    pub short_name: String,
    pub logo_object_key: Option<String>,
    pub letterhead_json: serde_json::Value,
    pub operating_hours_json: serde_json::Value,
    pub require_letter_for_group: bool,
    pub use_visitor_badge: bool,
    pub pii_retention_days: i32,
    pub is_active: bool,
    pub updated_at: Timestamp,
}

impl From<Agency> for AgencySettingsView {
    fn from(agency: Agency) -> Self {
        Self {
            id: agency.id,
            slug: agency.slug,
            name: agency.name,
            short_name: agency.short_name,
            logo_object_key: agency.logo_object_key,
            letterhead_json: agency.letterhead_json,
            operating_hours_json: agency.operating_hours_json,
            require_letter_for_group: agency.require_letter_for_group,
            use_visitor_badge: agency.use_visitor_badge,
            pii_retention_days: agency.pii_retention_days,
            is_active: agency.is_active,
            updated_at: agency.updated_at,
        }
    }
}

#[derive(Serialize)]
pub struct AgencySettingsResponse {
    pub data: AgencySettingsView,
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    request: Request,
) -> laravel::Result<Json<AgencySettingsResponse>> {
    let scoped = request.extension::<ScopedAgency>().or_abort(403)?;
    let agency = Agency::find(scoped.0).await?.or_abort(404)?;
    user.authorize(AgencyPolicy::view, &agency).await?;

    Ok(Json(AgencySettingsResponse {
        data: AgencySettingsView::from(agency),
    }))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    input: ValidRequest<UpdateAgencySettingsInput>,
) -> laravel::Result<Json<AgencySettingsResponse>> {
    let scoped = input.request().extension::<ScopedAgency>().or_abort(403)?;
    let mut agency = Agency::find(scoped.0).await?.or_abort(404)?;
    user.authorize(AgencyPolicy::update, &agency).await?;

    let (form, req) = input.into_parts();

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

    let next_letterhead = match form.letterhead_json {
        Sometimes::Present(val) => {
            if !val.is_object() {
                return Err(InvalidInput::new()
                    .with("letterhead_json", "Kop surat OPD harus berupa objek JSON.")
                    .into());
            }
            val
        }
        Sometimes::Missing => agency.letterhead_json.clone(),
    };

    let next_hours = match form.operating_hours_json {
        Sometimes::Present(val) => {
            if !val.is_object() {
                return Err(InvalidInput::new()
                    .with("operating_hours_json", "Jam operasional OPD harus berupa objek JSON.")
                    .into());
            }
            if let Some(tz) = val.get("timezone").and_then(|v| v.as_str()).map(str::trim)
                && !tz.is_empty()
                && Timestamp::UNIX_EPOCH.in_tz(tz).is_err()
            {
                return Err(InvalidInput::new()
                    .with("operating_hours_json", "Zona waktu pada jam operasional tidak valid.")
                    .into());
            }
            val
        }
        Sometimes::Missing => agency.operating_hours_json.clone(),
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

    db::transaction(async |_| {
        update!(agency {
            name: next_name.clone(),
            short_name: next_short_name.clone(),
            letterhead_json: next_letterhead,
            operating_hours_json: next_hours,
            require_letter_for_group: next_require_letter,
            use_visitor_badge: next_use_badge,
            pii_retention_days: next_retention,
        })
        .await?;

        record_audit_log(AuditEntry::from_request(
            Some(&req),
            Some(agency.id),
            Some(user.id),
            "agency.settings_updated",
            "agency",
            Some(agency.id),
            json!({
                "name": next_name,
                "short_name": next_short_name,
                "require_letter_for_group": next_require_letter,
                "use_visitor_badge": next_use_badge,
                "pii_retention_days": next_retention,
            }),
        ))
        .await?;

        Ok::<_, laravel::Error>(())
    })
    .await?;

    Ok(Json(AgencySettingsResponse {
        data: AgencySettingsView::from(agency),
    }))
}

pub async fn upload_logo(
    Authenticated(user): Authenticated<User>,
    input: ValidRequest<UploadAgencyLogoInput>,
) -> laravel::Result<Json<AgencySettingsResponse>> {
    let scoped = input.request().extension::<ScopedAgency>().or_abort(403)?;
    let mut agency = Agency::find(scoped.0).await?.or_abort(404)?;
    user.authorize(AgencyPolicy::update, &agency).await?;

    let (form, req) = input.into_parts();
    let previous_key = agency.logo_object_key.clone();
    let new_key = store_agency_logo(agency.id, &form.logo, "logo").await?;

    db::transaction(async |_| {
        update!(agency {
            logo_object_key: Some(new_key.clone()),
        })
        .await?;

        record_audit_log(AuditEntry::from_request(
            Some(&req),
            Some(agency.id),
            Some(user.id),
            "agency.logo_updated",
            "agency",
            Some(agency.id),
            json!({ "logo_object_key": new_key }),
        ))
        .await?;

        Ok::<_, laravel::Error>(())
    })
    .await?;

    if let Some(old_key) = previous_key.filter(|k| k != &new_key) {
        let _ = delete_if_present(Some(&old_key)).await;
    }

    Ok(Json(AgencySettingsResponse {
        data: AgencySettingsView::from(agency),
    }))
}
