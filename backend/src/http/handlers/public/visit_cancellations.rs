use laravel::db;
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::json;

use crate::actions::notifications::{dispatch_email_jobs, notify_visit_cancelled};
use crate::actions::visits::record_visit_event;
use crate::domain::visit_state::{self, VisitTransition};
use crate::http::handlers::public::{
    OptionalTrackingTokenQuery, PublicVisitDetailResponse, build_public_visit_detail, load_public_visit_by_token,
};
use crate::models::Agency;

#[laravel::input]
#[validate(anyone)]
pub struct CancelPublicVisitInput {
    pub token: Option<String>,
    #[validate(max_length(500))]
    pub reason: Option<String>,
}

pub async fn store(
    Params(code): Params<String>,
    Query(query): Query<OptionalTrackingTokenQuery>,
    input: ValidRequest<CancelPublicVisitInput>,
) -> laravel::Result<Json<PublicVisitDetailResponse>> {
    let token = input.token.as_deref().or(query.token.as_deref()).unwrap_or("");
    let mut visit = load_public_visit_by_token(&code, token).await?;

    let next_status = match visit_state::transition(visit.status, VisitTransition::Cancel) {
        Ok(status) => status,
        Err(err) => laravel::abort!(409, "{err}"),
    };

    let clean_reason = input
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|val| !val.is_empty())
        .map(str::to_owned);

    let agency = Agency::find(visit.agency_id).await?.or_abort(404)?;
    let reason_for_email = clean_reason.clone();

    let email_jobs = db::transaction(async |_| {
        update!(visit { status: next_status }).await?;

        record_visit_event(
            visit.id,
            visit.agency_id,
            "visit.cancelled",
            None,
            clean_reason,
            json!({ "cancelled_by": "visitor" }),
        )
        .await?;

        notify_visit_cancelled(&visit, &agency, reason_for_email.as_deref()).await
    })
    .await?;

    dispatch_email_jobs(email_jobs).await?;

    let detail = build_public_visit_detail(visit).await?;
    Ok(Json(detail))
}
