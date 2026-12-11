use laravel::prelude::*;
use laravel::validation::{InvalidInput, ValidRequest};
use serde::{Deserialize, Serialize};

use crate::actions::visits::{check_in_visit, check_out_visit};
use crate::http::handlers::public::{PublicVisitMemberView, PublicVisitView};
use crate::http::middleware::kiosk_scope::ScopedKiosk;
use crate::models::{Agency, Visit, VisitMember, VisitStatus};
use crate::services::qr;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum KioskScanAction {
    Auto,
    CheckIn,
    CheckOut,
}

#[laravel::input]
#[validate(anyone)]
pub struct KioskScanInput {
    #[validate(required, max_length(255))]
    pub code: String,
    #[validate(min_value(1), max_value(500))]
    pub actual_guest_count: Option<i32>,
    pub action: Option<KioskScanAction>,
}

#[derive(Serialize)]
pub struct KioskScanResponse {
    pub action: &'static str,
    pub visit: PublicVisitView,
    pub members: Vec<PublicVisitMemberView>,
}

pub async fn store(input: ValidRequest<KioskScanInput>) -> laravel::Result<Json<KioskScanResponse>> {
    let scoped = *input.request().extension::<ScopedKiosk>().or_abort(401)?;
    let agency = Agency::find(scoped.agency_id).await?.or_abort(404)?;

    let (form, _request) = input.into_parts();
    let visit_code = qr::extract_visit_code(&form.code);
    if visit_code.is_empty() {
        return Err(InvalidInput::new()
            .with("code", "Kode Kunjungan atau payload QR tidak valid.")
            .into());
    }

    let visit = Visit::query()
        .filter(Visit::agency_id.eq(scoped.agency_id) & Visit::visit_code.eq(&visit_code))
        .first()
        .await?
        .or_abort(404)?;

    let requested_action = form.action.unwrap_or(KioskScanAction::Auto);

    let (action_label, updated_visit) = match (requested_action, visit.status) {
        (KioskScanAction::Auto | KioskScanAction::CheckIn, VisitStatus::Approved) => {
            let loc_id = visit.location_id.or(Some(scoped.location_id));
            let (updated, _event) = check_in_visit(
                visit,
                &agency,
                None,
                form.actual_guest_count,
                None,
                loc_id,
                Vec::new(),
                None,
                false,
                "kiosk",
            )
            .await?;
            ("checked_in", updated)
        }
        (KioskScanAction::Auto | KioskScanAction::CheckOut, VisitStatus::CheckedIn) => {
            let (updated, _event) = check_out_visit(visit, None, None, "kiosk").await?;
            ("checked_out", updated)
        }
        _ => {
            laravel::abort!(409, "Status kunjungan saat ini tidak mendukung aksi pemindaian Kiosk.");
        }
    };

    let members = VisitMember::query()
        .filter(VisitMember::visit_id.eq(updated_visit.id) & VisitMember::agency_id.eq(updated_visit.agency_id))
        .order_by(VisitMember::created_at.asc())
        .get()
        .await?
        .into_iter()
        .map(PublicVisitMemberView::from)
        .collect();

    Ok(Json(KioskScanResponse {
        action: action_label,
        visit: PublicVisitView::from(updated_visit),
        members,
    }))
}
