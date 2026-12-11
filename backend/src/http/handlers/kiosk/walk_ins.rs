use laravel::http::{Created, UploadedFile};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::ValidRequest;
use serde::Serialize;

use crate::actions::visits::{CreateWalkInParams, VisitMemberInput, create_walk_in_visit, parse_members_input};
use crate::http::handlers::public::{PublicVisitMemberView, PublicVisitView};
use crate::http::middleware::kiosk_scope::ScopedKiosk;
use crate::models::{Agency, IdDocType, PartyType};

#[laravel::input]
#[validate(anyone)]
pub struct KioskWalkInInput {
    #[validate(required)]
    pub department_id: Uuid,
    pub host_user_id: Option<Uuid>,
    #[validate(required)]
    pub party_type: PartyType,
    #[validate(required, max_length(150))]
    pub visitor_name: String,
    #[validate(max_length(255))]
    pub visitor_origin: Option<String>,
    #[validate(max_length(32))]
    pub visitor_phone: Option<String>,
    #[transform(lowercase)]
    #[validate(email, max_length(255))]
    pub visitor_email: Option<String>,
    pub id_doc_type: Option<IdDocType>,
    #[validate(max_length(64))]
    pub id_doc_number: Option<String>,
    #[validate(min_value(1), max_value(500))]
    pub planned_guest_count: Option<i32>,
    #[validate(min_value(1), max_value(500))]
    pub actual_guest_count: Option<i32>,
    #[validate(required, max_length(100))]
    pub purpose_category: String,
    #[validate(max_length(1000))]
    pub purpose_detail: Option<String>,
    #[validate(accepted)]
    pub privacy_consent_accepted: bool,
    #[serde(default)]
    pub members: Vec<VisitMemberInput>,
    pub members_json: Option<String>,
    pub photo: Option<UploadedFile>,
}

#[derive(Serialize)]
pub struct KioskWalkInResponse {
    pub visit: PublicVisitView,
    pub visit_code: String,
    pub members: Vec<PublicVisitMemberView>,
}

pub async fn store(input: ValidRequest<KioskWalkInInput>) -> laravel::Result<Created<KioskWalkInResponse>> {
    let scoped = *input.request().extension::<ScopedKiosk>().or_abort(401)?;
    let agency = Agency::find(scoped.agency_id).await?.or_abort(404)?;

    let (form, _request) = input.into_parts();
    let members = parse_members_input(form.members, form.members_json.as_deref())?;

    let (visit, created_members, _event) = create_walk_in_visit(CreateWalkInParams {
        agency: &agency,
        department_id: form.department_id,
        location_id: Some(scoped.location_id),
        host_user_id: form.host_user_id,
        party_type: form.party_type,
        visitor_name: form.visitor_name,
        visitor_origin: form.visitor_origin,
        visitor_phone: form.visitor_phone,
        visitor_email: form.visitor_email,
        id_doc_type: form.id_doc_type,
        id_doc_number: form.id_doc_number,
        planned_guest_count: form.planned_guest_count,
        actual_guest_count: form.actual_guest_count,
        purpose_category: form.purpose_category,
        purpose_detail: form.purpose_detail,
        visitor_badge_number: None,
        members,
        photo: form.photo.as_ref(),
        actor_user_id: None,
        require_badge: false,
        source: "kiosk",
    })
    .await?;

    let visit_code = visit.visit_code.clone();
    let members_view = created_members.into_iter().map(PublicVisitMemberView::from).collect();

    Ok(Created(KioskWalkInResponse {
        visit: PublicVisitView::from(visit),
        visit_code,
        members: members_view,
    }))
}
