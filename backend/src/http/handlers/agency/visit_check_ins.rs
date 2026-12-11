use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::ValidRequest;

use crate::actions::visits::check_in_visit;
use crate::http::handlers::agency::visits::{VisitDetailResponse, build_agency_visit_detail};
use crate::http::middleware::agency_scope::ScopedAgency;
use crate::models::{Agency, User, Visit, VisitPolicy};

#[laravel::input]
#[validate(anyone)]
pub struct CheckInVisitInput {
    #[validate(min_value(1), max_value(500))]
    pub actual_guest_count: Option<i32>,
    #[validate(max_length(64))]
    pub visitor_badge_number: Option<String>,
    pub location_id: Option<Uuid>,
    #[serde(default)]
    pub checked_in_member_ids: Vec<Uuid>,
    #[validate(max_length(500))]
    pub note: Option<String>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params(visit_id): Params<Uuid>,
    input: ValidRequest<CheckInVisitInput>,
) -> laravel::Result<Json<VisitDetailResponse>> {
    let scoped = input.request().extension::<ScopedAgency>().or_abort(403)?;
    let visit = Visit::find(visit_id).await?.or_abort(404)?;
    user.authorize(VisitPolicy::check_in_out, &visit).await?;
    laravel::abort_if(visit.agency_id != scoped.0, 404)?;

    let agency = Agency::find(scoped.0).await?.or_abort(404)?;
    let (form, _request) = input.into_parts();

    let (visit, _event) = check_in_visit(
        visit,
        &agency,
        Some(user.id),
        form.actual_guest_count,
        form.visitor_badge_number,
        form.location_id,
        form.checked_in_member_ids,
        form.note,
        true,
        "receptionist",
    )
    .await?;

    Ok(Json(build_agency_visit_detail(visit).await?))
}
