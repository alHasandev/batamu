pub mod csrf;
pub mod passwords;
pub mod sessions;
pub mod sso;

use laravel::str::Uuid;
use serde::Serialize;

use crate::models::{Agency, User, UserRole};

#[derive(Serialize)]
pub struct AuthAgencySummary {
    pub id: Uuid,
    pub slug: String,
    pub name: String,
    pub short_name: String,
}

#[derive(Serialize)]
pub struct AuthUserView {
    pub id: Uuid,
    pub agency_id: Option<Uuid>,
    pub department_id: Option<Uuid>,
    pub role: UserRole,
    pub nip: Option<String>,
    pub email: String,
    pub full_name: String,
    pub job_title: Option<String>,
    pub sso_provider: Option<String>,
    pub is_active: bool,
    pub agency: Option<AuthAgencySummary>,
}

pub async fn build_auth_user_view(user: &User) -> laravel::Result<AuthUserView> {
    let agency = match user.agency_id {
        Some(agency_id) => Agency::find(agency_id).await?.map(|ag| AuthAgencySummary {
            id: ag.id,
            slug: ag.slug,
            name: ag.name,
            short_name: ag.short_name,
        }),
        None => None,
    };

    Ok(AuthUserView {
        id: user.id,
        agency_id: user.agency_id,
        department_id: user.department_id,
        role: user.role,
        nip: user.nip.clone(),
        email: user.email.clone(),
        full_name: user.full_name.clone(),
        job_title: user.job_title.clone(),
        sso_provider: user.sso_provider.clone(),
        is_active: user.is_active,
        agency,
    })
}
