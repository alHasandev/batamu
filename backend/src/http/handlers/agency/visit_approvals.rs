use laravel::db;
use laravel::model::update;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::ValidRequest;
use serde_json::json;

use crate::actions::notifications::{dispatch_email_jobs, notify_visit_approved};
use crate::actions::visits::{ensure_location_in_agency, record_visit_event};
use crate::domain::visit_state::{self, VisitTransition};
use crate::http::handlers::agency::visits::{VisitDetailResponse, build_agency_visit_detail};
use crate::http::middleware::agency_scope::ScopedAgency;
use crate::models::{Agency, User, Visit, VisitPolicy};

#[laravel::input]
#[validate(anyone)]
pub struct ApproveVisitInput {
    pub location_id: Option<Uuid>,
    #[validate(max_length(500))]
    pub note: Option<String>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params(visit_id): Params<Uuid>,
    input: ValidRequest<ApproveVisitInput>,
) -> laravel::Result<Json<VisitDetailResponse>> {
    let scoped = input.request().extension::<ScopedAgency>().or_abort(403)?;
    let mut visit = Visit::find(visit_id).await?.or_abort(404)?;
    user.authorize(VisitPolicy::decide, &visit).await?;
    laravel::abort_if(visit.agency_id != scoped.0, 404)?;

    let next_status = match visit_state::transition(visit.status, VisitTransition::Approve) {
        Ok(status) => status,
        Err(err) => laravel::abort!(409, "{err}"),
    };

    let next_location_id = if let Some(loc_id) = input.location_id {
        ensure_location_in_agency(scoped.0, loc_id).await?;
        Some(loc_id)
    } else {
        visit.location_id
    };

    let clean_note = input
        .note
        .as_deref()
        .map(str::trim)
        .filter(|val| !val.is_empty())
        .map(str::to_owned);

    let agency = Agency::find(scoped.0).await?.or_abort(404)?;

    let email_jobs = db::transaction(async |_| {
        update!(visit {
            status: next_status,
            location_id: next_location_id,
        })
        .await?;

        record_visit_event(
            visit.id,
            visit.agency_id,
            "visit.approved",
            Some(user.id),
            clean_note,
            json!({ "location_id": next_location_id }),
        )
        .await?;

        notify_visit_approved(&visit, &agency, user.id).await
    })
    .await?;

    dispatch_email_jobs(email_jobs).await?;

    Ok(Json(build_agency_visit_detail(visit).await?))
}
