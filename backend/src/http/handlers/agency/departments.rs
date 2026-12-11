use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::validation::{InvalidInput, Sometimes, ValidRequest};
use serde::Serialize;
use serde_json::json;

use crate::actions::audit::{AuditEntry, record_audit_log};
use crate::http::middleware::agency_scope::ScopedAgency;
use crate::models::{Department, DepartmentPolicy, User, Visit};

#[laravel::query]
pub struct DepartmentFilters {
    pub active_only: Option<bool>,
}

#[laravel::input]
#[validate(anyone)]
pub struct StoreDepartmentInput {
    #[validate(required, max_length(150))]
    pub name: String,
    #[transform(uppercase)]
    #[validate(required, max_length(50))]
    pub code: String,
    pub parent_id: Option<Uuid>,
    pub is_active: Option<bool>,
}

#[laravel::input]
#[validate(anyone)]
pub struct UpdateDepartmentInput {
    #[validate(required, max_length(150))]
    pub name: Sometimes<String>,
    #[transform(uppercase)]
    #[validate(required, max_length(50))]
    pub code: Sometimes<String>,
    pub parent_id: Sometimes<Option<Uuid>>,
    pub is_active: Sometimes<bool>,
}

#[derive(Serialize)]
pub struct DepartmentView {
    pub id: Uuid,
    pub agency_id: Uuid,
    pub parent_id: Option<Uuid>,
    pub name: String,
    pub code: String,
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl From<Department> for DepartmentView {
    fn from(dept: Department) -> Self {
        Self {
            id: dept.id,
            agency_id: dept.agency_id,
            parent_id: dept.parent_id,
            name: dept.name,
            code: dept.code,
            is_active: dept.is_active,
            created_at: dept.created_at,
            updated_at: dept.updated_at,
        }
    }
}

#[derive(Serialize)]
pub struct DepartmentListResponse {
    pub data: Vec<DepartmentView>,
}

#[derive(Serialize)]
pub struct DepartmentResponse {
    pub data: DepartmentView,
}

async fn ensure_valid_parent(agency_id: Uuid, parent_id: Option<Uuid>, self_id: Option<Uuid>) -> laravel::Result<()> {
    let Some(pid) = parent_id else {
        return Ok(());
    };
    if Some(pid) == self_id {
        return Err(InvalidInput::new()
            .with("parent_id", "Unit Kerja induk tidak boleh menunjuk dirinya sendiri.")
            .into());
    }
    let exists = Department::query()
        .filter(Department::id.eq(pid) & Department::agency_id.eq(agency_id))
        .exists()
        .await?;
    if !exists {
        return Err(InvalidInput::new()
            .with("parent_id", "Unit Kerja induk tidak ditemukan pada OPD ini.")
            .into());
    }
    Ok(())
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(filters): Query<DepartmentFilters>,
    request: Request,
) -> laravel::Result<Json<DepartmentListResponse>> {
    user.authorize(DepartmentPolicy::view_any, ()).await?;
    let scoped = request.extension::<ScopedAgency>().or_abort(403)?;

    let departments = Department::query()
        .filter(Department::agency_id.eq(scoped.0))
        .when(filters.active_only.unwrap_or(false), |q| {
            q.filter(Department::is_active.eq(true))
        })
        .order_by(Department::name.asc())
        .get()
        .await?;

    let data = departments.into_iter().map(DepartmentView::from).collect();
    Ok(Json(DepartmentListResponse { data }))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    input: ValidRequest<StoreDepartmentInput>,
) -> laravel::Result<laravel::http::Created<DepartmentResponse>> {
    user.authorize(DepartmentPolicy::create, ()).await?;
    let scoped_id = input.request().extension::<ScopedAgency>().or_abort(403)?.0;
    let (form, req) = input.into_parts();

    let clean_name = form.name.trim().to_owned();
    let clean_code = form.code.trim().to_uppercase();
    if clean_name.is_empty() {
        return Err(InvalidInput::new().with("name", "Nama Unit Kerja wajib diisi.").into());
    }
    if clean_code.is_empty() {
        return Err(InvalidInput::new().with("code", "Kode Unit Kerja wajib diisi.").into());
    }

    ensure_valid_parent(scoped_id, form.parent_id, None).await?;

    let duplicate_code = Department::query()
        .filter(Department::agency_id.eq(scoped_id) & Department::code.eq(&clean_code))
        .exists()
        .await?;
    if duplicate_code {
        return Err(InvalidInput::new()
            .with("code", "Kode Unit Kerja sudah digunakan pada OPD ini.")
            .into());
    }

    let is_active = form.is_active.unwrap_or(true);
    let dept = db::transaction(async |_| {
        let dept = create!(Department {
            agency_id: scoped_id,
            parent_id: form.parent_id,
            name: clean_name.clone(),
            code: clean_code.clone(),
            is_active,
        })
        .await?;

        record_audit_log(AuditEntry::from_request(
            Some(&req),
            Some(scoped_id),
            Some(user.id),
            "department.created",
            "department",
            Some(dept.id),
            json!({ "name": clean_name, "code": clean_code, "is_active": is_active }),
        ))
        .await?;

        Ok::<_, laravel::Error>(dept)
    })
    .await?;

    Ok(laravel::http::Created(DepartmentResponse {
        data: DepartmentView::from(dept),
    }))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    Params(dept_id): Params<Uuid>,
    input: ValidRequest<UpdateDepartmentInput>,
) -> laravel::Result<Json<DepartmentResponse>> {
    let scoped_id = input.request().extension::<ScopedAgency>().or_abort(403)?.0;
    let mut dept = Department::find(dept_id).await?.or_abort(404)?;
    user.authorize(DepartmentPolicy::update, &dept).await?;
    laravel::abort_if(dept.agency_id != scoped_id, 404)?;

    let (form, req) = input.into_parts();

    let next_name = match form.name {
        Sometimes::Present(v) => {
            let trimmed = v.trim().to_owned();
            if trimmed.is_empty() {
                return Err(InvalidInput::new().with("name", "Nama Unit Kerja wajib diisi.").into());
            }
            trimmed
        }
        Sometimes::Missing => dept.name.clone(),
    };

    let next_code = match form.code {
        Sometimes::Present(v) => {
            let trimmed = v.trim().to_uppercase();
            if trimmed.is_empty() {
                return Err(InvalidInput::new().with("code", "Kode Unit Kerja wajib diisi.").into());
            }
            trimmed
        }
        Sometimes::Missing => dept.code.clone(),
    };

    let next_parent_id = match form.parent_id {
        Sometimes::Present(pid) => pid,
        Sometimes::Missing => dept.parent_id,
    };

    let next_is_active = match form.is_active {
        Sometimes::Present(active) => active,
        Sometimes::Missing => dept.is_active,
    };

    ensure_valid_parent(scoped_id, next_parent_id, Some(dept.id)).await?;

    let duplicate_code = Department::query()
        .filter(Department::agency_id.eq(scoped_id) & Department::code.eq(&next_code) & Department::id.ne(dept.id))
        .exists()
        .await?;
    if duplicate_code {
        return Err(InvalidInput::new()
            .with("code", "Kode Unit Kerja sudah digunakan pada OPD ini.")
            .into());
    }

    db::transaction(async |_| {
        update!(dept {
            name: next_name.clone(),
            code: next_code.clone(),
            parent_id: next_parent_id,
            is_active: next_is_active,
        })
        .await?;

        record_audit_log(AuditEntry::from_request(
            Some(&req),
            Some(scoped_id),
            Some(user.id),
            "department.updated",
            "department",
            Some(dept.id),
            json!({ "name": next_name, "code": next_code, "is_active": next_is_active }),
        ))
        .await?;

        Ok::<_, laravel::Error>(())
    })
    .await?;

    Ok(Json(DepartmentResponse {
        data: DepartmentView::from(dept),
    }))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params(dept_id): Params<Uuid>,
    request: Request,
) -> laravel::Result<Json<serde_json::Value>> {
    let scoped = request.extension::<ScopedAgency>().or_abort(403)?;
    let dept = Department::find(dept_id).await?.or_abort(404)?;
    user.authorize(DepartmentPolicy::delete, &dept).await?;
    laravel::abort_if(dept.agency_id != scoped.0, 404)?;

    let has_visits = Visit::query()
        .filter(Visit::agency_id.eq(scoped.0) & Visit::department_id.eq(dept.id))
        .exists()
        .await?;
    let has_children = Department::query()
        .filter(Department::agency_id.eq(scoped.0) & Department::parent_id.eq(Some(dept.id)))
        .exists()
        .await?;
    let has_users = User::query()
        .filter(User::agency_id.eq(Some(scoped.0)) & User::department_id.eq(Some(dept.id)))
        .exists()
        .await?;

    if has_visits || has_children || has_users {
        laravel::abort!(
            409,
            "Unit Kerja masih memiliki data kunjungan, pegawai, atau sub-unit terkait. Nonaktifkan statusnya sebagai gantinya."
        );
    }

    let id = dept.id;
    let code = dept.code.clone();
    let name = dept.name.clone();

    db::transaction(async |_| {
        dept.delete().await?;
        record_audit_log(AuditEntry::from_request(
            Some(&request),
            Some(scoped.0),
            Some(user.id),
            "department.deleted",
            "department",
            Some(id),
            json!({ "code": code, "name": name }),
        ))
        .await?;
        Ok::<_, laravel::Error>(())
    })
    .await?;

    Ok(Json(json!({ "message": "Unit Kerja berhasil dihapus." })))
}
