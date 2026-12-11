use laravel::db;
use laravel::model::update;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::ValidRequest;
use serde_json::json;

use crate::actions::notifications::{dispatch_email_jobs, notify_visit_rejected};
use crate::actions::visits::record_visit_event;
use crate::domain::visit_state::{self, VisitTransition};
use crate::http::handlers::agency::visits::{VisitDetailResponse, build_agency_visit_detail};
use crate::http::middleware::agency_scope::ScopedAgency;
use crate::models::{Agency, User, Visit, VisitPolicy};

#[laravel::input]
#[validate(anyone)]
pub struct RejectVisitInput {
    #[validate(required, max_length(1000))]
    pub reason: String,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params(visit_id): Params<Uuid>,
    input: ValidRequest<RejectVisitInput>,
) -> laravel::Result<Json<VisitDetailResponse>> {
    let scoped = input.request().extension::<ScopedAgency>().or_abort(403)?;
    let mut visit = Visit::find(visit_id).await?.or_abort(404)?;
    user.authorize(VisitPolicy::decide, &visit).await?;
    laravel::abort_if(visit.agency_id != scoped.0, 404)?;

    let next_status = match visit_state::transition(visit.status, VisitTransition::Reject) {
        Ok(status) => status,
        Err(err) => laravel::abort!(409, "{err}"),
    };

    let clean_reason = input.reason.trim().to_owned();

    let agency = Agency::find(scoped.0).await?.or_abort(404)?;

    let email_jobs = db::transaction(async |_| {
        update!(visit { status: next_status }).await?;

        record_visit_event(
            visit.id,
            visit.agency_id,
            "visit.rejected",
            Some(user.id),
            Some(clean_reason.clone()),
            json!({ "reason": clean_reason }),
        )
        .await?;

        notify_visit_rejected(&visit, &agency, &clean_reason).await
    })
    .await?;

    dispatch_email_jobs(email_jobs).await?;

    Ok(Json(build_agency_visit_detail(visit).await?))
}
