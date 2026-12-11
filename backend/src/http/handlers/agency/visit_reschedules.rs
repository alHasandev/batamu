use laravel::db;
use laravel::model::update;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::validation::ValidRequest;
use serde::Serialize;
use serde_json::json;

use crate::actions::notifications::{dispatch_email_jobs, notify_visit_rescheduled};
use crate::actions::visits::record_visit_event;
use crate::domain::schedule::{ScheduleWarning, evaluate_schedule_warnings};
use crate::domain::visit_state::{self, VisitTransition};
use crate::http::handlers::agency::visits::{
    AgencyVisitEventView, AgencyVisitMemberView, AgencyVisitView, build_agency_visit_detail,
};
use crate::http::middleware::agency_scope::ScopedAgency;
use crate::models::{Agency, User, Visit, VisitPolicy};

#[laravel::input]
#[validate(anyone)]
pub struct RescheduleVisitInput {
    #[validate(required)]
    pub scheduled_start_at: Timestamp,
    #[validate(required, after(scheduled_start_at))]
    pub scheduled_end_at: Timestamp,
    #[validate(max_length(1000))]
    pub reason: Option<String>,
}

#[derive(Serialize)]
pub struct AgencyRescheduleResponse {
    pub data: AgencyVisitView,
    pub members: Vec<AgencyVisitMemberView>,
    pub events: Vec<AgencyVisitEventView>,
    pub warnings: Vec<ScheduleWarning>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params(visit_id): Params<Uuid>,
    input: ValidRequest<RescheduleVisitInput>,
) -> laravel::Result<Json<AgencyRescheduleResponse>> {
    let scoped = input.request().extension::<ScopedAgency>().or_abort(403)?;
    let mut visit = Visit::find(visit_id).await?.or_abort(404)?;
    user.authorize(VisitPolicy::decide, &visit).await?;
    laravel::abort_if(visit.agency_id != scoped.0, 404)?;

    let next_status = match visit_state::transition(visit.status, VisitTransition::ProposeReschedule) {
        Ok(status) => status,
        Err(err) => laravel::abort!(409, "{err}"),
    };

    let agency = Agency::find(scoped.0).await?.or_abort(404)?;
    let new_start = input.scheduled_start_at;
    let new_end = input.scheduled_end_at;
    let warnings = evaluate_schedule_warnings(&agency, visit.host_user_id, new_start, new_end, Some(visit.id)).await?;
    let warnings_json = serde_json::to_value(&warnings).unwrap_or_else(|_| json!([]));

    let previous_start = visit.scheduled_start_at;
    let previous_end = visit.scheduled_end_at;
    let clean_reason = input
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|val| !val.is_empty())
        .map(str::to_owned);

    let reason_for_email = clean_reason.clone();

    let email_jobs = db::transaction(async |_| {
        update!(visit {
            status: next_status,
            scheduled_start_at: Some(new_start),
            scheduled_end_at: Some(new_end),
        })
        .await?;

        record_visit_event(
            visit.id,
            visit.agency_id,
            "visit.rescheduled",
            Some(user.id),
            clean_reason,
            json!({
                "previous_start_at": previous_start,
                "previous_end_at": previous_end,
                "scheduled_start_at": new_start,
                "scheduled_end_at": new_end,
                "warnings": warnings_json,
            }),
        )
        .await?;

        notify_visit_rescheduled(&visit, &agency, reason_for_email.as_deref()).await
    })
    .await?;

    dispatch_email_jobs(email_jobs).await?;

    let detail = build_agency_visit_detail(visit).await?;
    Ok(Json(AgencyRescheduleResponse {
        data: detail.data,
        members: detail.members,
        events: detail.events,
        warnings,
    }))
}
