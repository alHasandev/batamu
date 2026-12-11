use laravel::db;
use laravel::hash::Password;
use laravel::model::create;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::{InvalidInput, ValidRequest};
use serde::Serialize;
use serde_json::json;

use crate::actions::audit::{AuditEntry, record_audit_log};
use crate::http::handlers::parent::agencies::ParentAgencyAdminView;
use crate::models::{Agency, User, UserPolicy, UserRole};

#[laravel::input]
#[validate(anyone)]
pub struct StoreAgencyAdminInput {
    #[validate(required, max_length(150))]
    pub full_name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255))]
    pub email: String,
    #[validate(max_length(50))]
    pub nip: Option<String>,
    #[validate(max_length(150))]
    pub job_title: Option<String>,
    #[validate(required, password)]
    pub password: Password,
}

#[derive(Serialize)]
pub struct ParentAgencyAdminResponse {
    pub data: ParentAgencyAdminView,
}

pub async fn store(
    Authenticated(actor): Authenticated<User>,
    Params(agency_id): Params<Uuid>,
    input: ValidRequest<StoreAgencyAdminInput>,
) -> laravel::Result<laravel::http::Created<ParentAgencyAdminResponse>> {
    actor.authorize(UserPolicy::create_agency_admin, ()).await?;
    let agency = Agency::find(agency_id).await?.or_abort(404)?;

    let (form, req) = input.into_parts();
    let clean_name = form.full_name.trim().to_owned();
    if clean_name.is_empty() {
        return Err(InvalidInput::new()
            .with("full_name", "Nama lengkap Admin OPD wajib diisi.")
            .into());
    }

    let clean_email = form.email.trim().to_lowercase();
    let duplicate_email = User::query().filter(User::email.eq(&clean_email)).exists().await?;
    if duplicate_email {
        return Err(InvalidInput::new()
            .with("email", "Alamat email sudah digunakan oleh akun lain.")
            .into());
    }

    let clean_nip = form.nip.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
    let clean_title = form
        .job_title
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
        .or_else(|| Some("Admin OPD".to_owned()));

    let created = db::transaction(async |_| {
        let created = create!(User {
            agency_id: Some(agency.id),
            department_id: None::<Uuid>,
            role: UserRole::AgencyAdmin,
            nip: clean_nip,
            email: clean_email.clone(),
            full_name: clean_name.clone(),
            job_title: clean_title,
            password_hash: &form.password,
            is_active: true,
        })
        .await?;

        record_audit_log(AuditEntry::from_request(
            Some(&req),
            Some(agency.id),
            Some(actor.id),
            "agency.admin_user_created",
            "user",
            Some(created.id),
            json!({
                "agency_slug": agency.slug,
                "email": clean_email,
                "role": "agency_admin",
            }),
        ))
        .await?;

        Ok::<_, laravel::Error>(created)
    })
    .await?;

    Ok(laravel::http::Created(ParentAgencyAdminResponse {
        data: ParentAgencyAdminView::from(created),
    }))
}
