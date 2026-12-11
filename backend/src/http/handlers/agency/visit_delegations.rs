use laravel::db;
use laravel::model::update;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::ValidRequest;
use serde_json::json;

use crate::actions::notifications::notify_visit_delegated;
use crate::actions::visits::{ensure_department_in_agency, ensure_host_in_agency, record_visit_event};
use crate::domain::visit_state;
use crate::http::handlers::agency::visits::{VisitDetailResponse, build_agency_visit_detail};
use crate::http::middleware::agency_scope::ScopedAgency;
use crate::models::{User, Visit, VisitPolicy};

#[laravel::input]
#[validate(anyone)]
pub struct DelegateVisitInput {
    #[validate(required)]
    pub department_id: Uuid,
    pub host_user_id: Option<Uuid>,
    #[validate(max_length(500))]
    pub note: Option<String>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params(visit_id): Params<Uuid>,
    input: ValidRequest<DelegateVisitInput>,
) -> laravel::Result<Json<VisitDetailResponse>> {
    let scoped = input.request().extension::<ScopedAgency>().or_abort(403)?;
    let mut visit = Visit::find(visit_id).await?.or_abort(404)?;
    user.authorize(VisitPolicy::decide, &visit).await?;
    laravel::abort_if(visit.agency_id != scoped.0, 404)?;

    if !visit_state::can_delegate(visit.status) {
        laravel::abort!(
            409,
            "Kunjungan hanya dapat didelegasikan pada status menunggu persetujuan atau disetujui."
        );
    }

    ensure_department_in_agency(scoped.0, input.department_id).await?;
    if let Some(host_id) = input.host_user_id {
        ensure_host_in_agency(scoped.0, host_id).await?;
    }

    let previous_department_id = visit.department_id;
    let previous_host_user_id = visit.host_user_id;
    let next_department_id = input.department_id;
    let next_host_user_id = input.host_user_id;
    let clean_note = input
        .note
        .as_deref()
        .map(str::trim)
        .filter(|val| !val.is_empty())
        .map(str::to_owned);

    db::transaction(async |_| {
        update!(visit {
            department_id: next_department_id,
            host_user_id: next_host_user_id,
        })
        .await?;

        record_visit_event(
            visit.id,
            visit.agency_id,
            "visit.delegated",
            Some(user.id),
            clean_note,
            json!({
                "from_department_id": previous_department_id,
                "to_department_id": next_department_id,
                "from_host_user_id": previous_host_user_id,
                "to_host_user_id": next_host_user_id,
            }),
        )
        .await?;

        notify_visit_delegated(&visit, user.id).await?;

        Ok::<_, laravel::Error>(())
    })
    .await?;

    Ok(Json(build_agency_visit_detail(visit).await?))
}
