use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::ValidRequest;

use crate::actions::visits::check_out_visit;
use crate::http::handlers::agency::visits::{VisitDetailResponse, build_agency_visit_detail};
use crate::http::middleware::agency_scope::ScopedAgency;
use crate::models::{User, Visit, VisitPolicy};

#[laravel::input]
#[validate(anyone)]
pub struct CheckOutVisitInput {
    #[validate(max_length(500))]
    pub note: Option<String>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params(visit_id): Params<Uuid>,
    input: ValidRequest<CheckOutVisitInput>,
) -> laravel::Result<Json<VisitDetailResponse>> {
    let scoped = input.request().extension::<ScopedAgency>().or_abort(403)?;
    let visit = Visit::find(visit_id).await?.or_abort(404)?;
    user.authorize(VisitPolicy::check_in_out, &visit).await?;
    laravel::abort_if(visit.agency_id != scoped.0, 404)?;

    let (visit, _event) = check_out_visit(visit, Some(user.id), input.note.clone(), "receptionist").await?;

    Ok(Json(build_agency_visit_detail(visit).await?))
}
