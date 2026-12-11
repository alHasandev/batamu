use laravel::auth::Auth;
use laravel::http::{Next, middleware};
use laravel::prelude::*;
use laravel::str::Uuid;

use crate::models::{Agency, User, UserRole};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScopedAgency(pub Uuid);

/// Enforces strict multi-OPD isolation on `/api/v1/agency/*` routes per ADR-0001:
/// - Rejects `super_admin` (`403`), inactive accounts (`403`), and unscoped parent executives (`403`).
/// - Verifies the bound OPD is active and injects `ScopedAgency(agency_id)` into request extensions.
#[middleware]
pub async fn agency_scope(auth: Auth<User>, mut request: Request, next: Next) -> laravel::Result<Response> {
    let Some(user) = auth.user().await? else {
        laravel::abort!(401, "Autentikasi diperlukan.");
    };

    if !user.is_active {
        laravel::abort!(403, "Akun pengguna tidak aktif.");
    }

    if user.role == UserRole::SuperAdmin {
        laravel::abort!(
            403,
            "Super Admin tidak diperbolehkan mengakses ruang lingkup operasional OPD."
        );
    }

    let Some(agency_id) = user.agency_id else {
        laravel::abort!(403, "Akun tingkat induk tidak terikat pada satu OPD.");
    };

    let active_agency = Agency::query()
        .filter(Agency::id.eq(agency_id) & Agency::is_active.eq(true))
        .exists()
        .await?;

    if !active_agency {
        laravel::abort!(403, "OPD terkait sedang tidak aktif.");
    }

    request.extensions_mut().insert(ScopedAgency(agency_id));

    Ok(next.run(request).await)
}

/// Enforces parent-portal access (`super_admin` or parent-level `executive` with `agency_id IS NULL`).
#[middleware]
pub async fn parent_scope(auth: Auth<User>, request: Request, next: Next) -> laravel::Result<Response> {
    let Some(user) = auth.user().await? else {
        laravel::abort!(401, "Autentikasi diperlukan.");
    };

    if !user.is_active {
        laravel::abort!(403, "Akun pengguna tidak aktif.");
    }

    let is_parent = user.role == UserRole::SuperAdmin || (user.role == UserRole::Executive && user.agency_id.is_none());

    if !is_parent {
        laravel::abort!(
            403,
            "Endpoint Portal Induk hanya dapat diakses oleh Super Admin atau Pimpinan Induk."
        );
    }

    Ok(next.run(request).await)
}

#[middleware]
pub async fn ensure_active_user(auth: Auth<User>, request: Request, next: Next) -> laravel::Result<Response> {
    if let Some(user) = auth.user().await?
        && !user.is_active
    {
        laravel::abort!(403, "Akun pengguna tidak aktif.");
    }

    Ok(next.run(request).await)
}
