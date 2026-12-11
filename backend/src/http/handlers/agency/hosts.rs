use laravel::prelude::*;
use serde::Serialize;

use crate::http::handlers::public::PublicHostItem;
use crate::http::middleware::agency_scope::ScopedAgency;
use crate::models::{User, UserRole, VisitPolicy};

#[derive(Serialize)]
pub struct HostListResponse {
    pub data: Vec<PublicHostItem>,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    request: Request,
) -> laravel::Result<Json<HostListResponse>> {
    user.authorize(VisitPolicy::view_any, ()).await?;
    let scoped = request.extension::<ScopedAgency>().or_abort(403)?;

    let hosts = User::query()
        .filter(
            User::agency_id.eq(Some(scoped.0))
                & User::is_active.eq(true)
                & User::role.is_in([UserRole::ApproverHost, UserRole::AgencyAdmin]),
        )
        .order_by(User::full_name.asc())
        .get()
        .await?;

    let data = hosts.into_iter().map(PublicHostItem::from).collect();
    Ok(Json(HostListResponse { data }))
}
