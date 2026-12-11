use laravel::db;
use laravel::hash::Password;
use laravel::model::create;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::validation::{InvalidInput, Sometimes, ValidRequest};
use serde::Serialize;
use serde_json::json;

use crate::actions::audit::{AuditEntry, record_audit_log};
use crate::http::middleware::agency_scope::ScopedAgency;
use crate::models::{Department, User, UserPolicy, UserRole, Visit};

#[laravel::input]
#[validate(anyone)]
pub struct StoreAgencyUserInput {
    pub department_id: Option<Uuid>,
    #[validate(required)]
    pub role: UserRole,
    #[validate(max_length(50))]
    pub nip: Option<String>,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255))]
    pub email: String,
    #[validate(required, max_length(150))]
    pub full_name: String,
    #[validate(max_length(150))]
    pub job_title: Option<String>,
    #[validate(required, password)]
    pub password: Password,
    pub is_active: Option<bool>,
}

#[laravel::input]
#[validate(anyone)]
pub struct UpdateAgencyUserInput {
    pub department_id: Sometimes<Option<Uuid>>,
    pub role: Sometimes<UserRole>,
    #[validate(max_length(50))]
    pub nip: Sometimes<Option<String>>,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255))]
    pub email: Sometimes<String>,
    #[validate(required, max_length(150))]
    pub full_name: Sometimes<String>,
    #[validate(max_length(150))]
    pub job_title: Sometimes<Option<String>>,
    #[validate(password)]
    pub password: Option<Password>,
    pub is_active: Sometimes<bool>,
}

#[derive(Serialize)]
pub struct AgencyUserView {
    pub id: Uuid,
    pub agency_id: Option<Uuid>,
    pub department_id: Option<Uuid>,
    pub role: UserRole,
    pub nip: Option<String>,
    pub email: String,
    pub full_name: String,
    pub job_title: Option<String>,
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl From<User> for AgencyUserView {
    fn from(user: User) -> Self {
        Self {
            id: user.id,
            agency_id: user.agency_id,
            department_id: user.department_id,
            role: user.role,
            nip: user.nip,
            email: user.email,
            full_name: user.full_name,
            job_title: user.job_title,
            is_active: user.is_active,
            created_at: user.created_at,
            updated_at: user.updated_at,
        }
    }
}

#[derive(Serialize)]
pub struct AgencyUserListResponse {
    pub data: Vec<AgencyUserView>,
}

#[derive(Serialize)]
pub struct AgencyUserResponse {
    pub data: AgencyUserView,
}

async fn validate_department_in_agency(agency_id: Uuid, department_id: Option<Uuid>) -> laravel::Result<()> {
    let Some(dept_id) = department_id else {
        return Ok(());
    };
    let exists = Department::query()
        .filter(Department::id.eq(dept_id) & Department::agency_id.eq(agency_id))
        .exists()
        .await?;
    if !exists {
        return Err(InvalidInput::new()
            .with("department_id", "Unit Kerja tidak ditemukan pada OPD ini.")
            .into());
    }
    Ok(())
}

fn ensure_allowed_agency_role(role: UserRole) -> laravel::Result<()> {
    if role == UserRole::SuperAdmin {
        return Err(InvalidInput::new()
            .with("role", "Admin OPD tidak diperbolehkan menetapkan peran Super Admin.")
            .into());
    }
    Ok(())
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    request: Request,
) -> laravel::Result<Json<AgencyUserListResponse>> {
    user.authorize(UserPolicy::view_any, ()).await?;
    let scoped = request.extension::<ScopedAgency>().or_abort(403)?;

    let users = User::query()
        .filter(User::agency_id.eq(Some(scoped.0)))
        .order_by(User::full_name.asc())
        .get()
        .await?;

    let data = users.into_iter().map(AgencyUserView::from).collect();
    Ok(Json(AgencyUserListResponse { data }))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    input: ValidRequest<StoreAgencyUserInput>,
) -> laravel::Result<laravel::http::Created<AgencyUserResponse>> {
    user.authorize(UserPolicy::create, ()).await?;
    let scoped_id = input.request().extension::<ScopedAgency>().or_abort(403)?.0;
    let (form, req) = input.into_parts();

    ensure_allowed_agency_role(form.role)?;
    validate_department_in_agency(scoped_id, form.department_id).await?;

    let clean_email = form.email.trim().to_lowercase();
    let duplicate_email = User::query().filter(User::email.eq(&clean_email)).exists().await?;
    if duplicate_email {
        return Err(InvalidInput::new()
            .with("email", "Alamat email sudah digunakan oleh akun lain.")
            .into());
    }

    let clean_name = form.full_name.trim().to_owned();
    if clean_name.is_empty() {
        return Err(InvalidInput::new()
            .with("full_name", "Nama lengkap pegawai wajib diisi.")
            .into());
    }

    let clean_nip = form.nip.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
    let clean_title = form.job_title.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
    let is_active = form.is_active.unwrap_or(true);

    let created = db::transaction(async |_| {
        let created = create!(User {
            agency_id: Some(scoped_id),
            department_id: form.department_id,
            role: form.role,
            nip: clean_nip,
            email: clean_email.clone(),
            full_name: clean_name.clone(),
            job_title: clean_title,
            password_hash: &form.password,
            is_active,
        })
        .await?;

        record_audit_log(AuditEntry::from_request(
            Some(&req),
            Some(scoped_id),
            Some(user.id),
            "user.created",
            "user",
            Some(created.id),
            json!({ "email": clean_email, "role": form.role, "is_active": is_active }),
        ))
        .await?;

        Ok::<_, laravel::Error>(created)
    })
    .await?;

    Ok(laravel::http::Created(AgencyUserResponse {
        data: AgencyUserView::from(created),
    }))
}

pub async fn update(
    Authenticated(actor): Authenticated<User>,
    Params(target_id): Params<Uuid>,
    input: ValidRequest<UpdateAgencyUserInput>,
) -> laravel::Result<Json<AgencyUserResponse>> {
    let scoped_id = input.request().extension::<ScopedAgency>().or_abort(403)?.0;
    let mut target = User::find(target_id).await?.or_abort(404)?;
    actor.authorize(UserPolicy::update, &target).await?;
    laravel::abort_if(target.agency_id != Some(scoped_id), 404)?;

    let (form, req) = input.into_parts();

    let next_role = match form.role {
        Sometimes::Present(r) => {
            ensure_allowed_agency_role(r)?;
            r
        }
        Sometimes::Missing => target.role,
    };

    let next_department_id = match form.department_id {
        Sometimes::Present(dept_id) => {
            validate_department_in_agency(scoped_id, dept_id).await?;
            dept_id
        }
        Sometimes::Missing => target.department_id,
    };

    let next_email = match form.email {
        Sometimes::Present(v) => v.trim().to_lowercase(),
        Sometimes::Missing => target.email.clone(),
    };
    let duplicate_email = User::query()
        .filter(User::email.eq(&next_email) & User::id.ne(target.id))
        .exists()
        .await?;
    if duplicate_email {
        return Err(InvalidInput::new()
            .with("email", "Alamat email sudah digunakan oleh akun lain.")
            .into());
    }

    let next_name = match form.full_name {
        Sometimes::Present(v) => {
            let trimmed = v.trim().to_owned();
            if trimmed.is_empty() {
                return Err(InvalidInput::new()
                    .with("full_name", "Nama lengkap pegawai wajib diisi.")
                    .into());
            }
            trimmed
        }
        Sometimes::Missing => target.full_name.clone(),
    };

    let next_nip = match form.nip {
        Sometimes::Present(opt) => opt.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty()),
        Sometimes::Missing => target.nip.clone(),
    };
    let next_title = match form.job_title {
        Sometimes::Present(opt) => opt.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty()),
        Sometimes::Missing => target.job_title.clone(),
    };
    let next_is_active = match form.is_active {
        Sometimes::Present(active) => active,
        Sometimes::Missing => target.is_active,
    };

    if target.id == actor.id && (!next_is_active || next_role != UserRole::AgencyAdmin) {
        return Err(InvalidInput::new()
            .with(
                "is_active",
                "Anda tidak dapat menonaktifkan akun sendiri atau menurunkan peran Admin OPD Anda sendiri.",
            )
            .into());
    }

    let password_updated = form
        .password
        .as_ref()
        .is_some_and(|pwd| !pwd.as_str().trim().is_empty());

    db::transaction(async |_| {
        let mut updater = target
            .update()
            .department_id(next_department_id)
            .role(next_role)
            .nip(next_nip)
            .email(next_email.clone())
            .full_name(next_name.clone())
            .job_title(next_title)
            .is_active(next_is_active);
        if let Some(ref pwd) = form.password
            && !pwd.as_str().trim().is_empty()
        {
            updater = updater.password_hash(pwd);
        }
        updater.await?;

        record_audit_log(AuditEntry::from_request(
            Some(&req),
            Some(scoped_id),
            Some(actor.id),
            "user.updated",
            "user",
            Some(target.id),
            json!({
                "email": next_email,
                "role": next_role,
                "is_active": next_is_active,
                "password_updated": password_updated,
            }),
        ))
        .await?;

        Ok::<_, laravel::Error>(())
    })
    .await?;

    Ok(Json(AgencyUserResponse {
        data: AgencyUserView::from(target),
    }))
}

pub async fn destroy(
    Authenticated(actor): Authenticated<User>,
    Params(target_id): Params<Uuid>,
    request: Request,
) -> laravel::Result<Json<serde_json::Value>> {
    let scoped = request.extension::<ScopedAgency>().or_abort(403)?;
    let target = User::find(target_id).await?.or_abort(404)?;
    actor.authorize(UserPolicy::update, &target).await?;
    laravel::abort_if(target.agency_id != Some(scoped.0), 404)?;

    if target.id == actor.id {
        return Err(InvalidInput::new()
            .with("user", "Anda tidak dapat menghapus akun Anda sendiri.")
            .into());
    }

    let has_visits = Visit::query()
        .filter(
            Visit::agency_id.eq(scoped.0)
                & (Visit::host_user_id.eq(Some(target.id))
                    | Visit::checked_in_by.eq(Some(target.id))
                    | Visit::checked_out_by.eq(Some(target.id))),
        )
        .exists()
        .await?;
    if has_visits {
        laravel::abort!(
            409,
            "Pegawai memiliki riwayat kunjungan terkait. Nonaktifkan status akunnya saja."
        );
    }

    let deleted_id = target.id;
    let deleted_email = target.email.clone();
    db::transaction(async |_| {
        target.delete().await?;
        record_audit_log(AuditEntry::from_request(
            Some(&request),
            Some(scoped.0),
            Some(actor.id),
            "user.deleted",
            "user",
            Some(deleted_id),
            json!({ "email": deleted_email }),
        ))
        .await?;
        Ok::<_, laravel::Error>(())
    })
    .await?;

    Ok(Json(json!({ "message": "Akun pegawai berhasil dihapus." })))
}
