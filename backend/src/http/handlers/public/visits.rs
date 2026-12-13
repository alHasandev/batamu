use laravel::db;
use laravel::http::{Created, UploadedFile};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::validation::{InvalidInput, ValidRequest};
use serde::Serialize;
use serde_json::json;

use crate::actions::notifications::{dispatch_email_jobs, notify_visit_submitted};
use crate::actions::visits::{
    CURRENT_PRIVACY_POLICY_VERSION, VisitMemberInput, encrypt_and_mask_pii, ensure_department_in_agency,
    ensure_host_in_agency, ensure_location_in_agency, ensure_meeting_room_in_agency, generate_unique_visit_code,
    parse_members_input, record_visit_event, validate_id_doc_pair,
};
use crate::domain::schedule::{ScheduleWarning, evaluate_room_schedule_warnings, evaluate_schedule_warnings};
use crate::http::handlers::public::{
    PublicVisitDetailResponse, PublicVisitMemberView, PublicVisitView, build_public_visit_detail,
    load_public_visit_by_token,
};
use crate::models::{Agency, IdDocType, PartyType, Visit, VisitKind, VisitMember, VisitStatus};
use crate::services::pii;
use crate::services::storage::{AttachmentKind, store_visit_attachment, validate_uploaded_file};

#[laravel::input]
#[validate(anyone)]
pub struct StorePublicVisitInput {
    #[validate(required)]
    pub department_id: Uuid,
    pub location_id: Option<Uuid>,
    pub meeting_room_id: Option<Uuid>,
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
    #[validate(required, max_length(100))]
    pub purpose_category: String,
    #[validate(max_length(1000))]
    pub purpose_detail: Option<String>,
    #[validate(required)]
    pub scheduled_start_at: Timestamp,
    #[validate(required, after(scheduled_start_at))]
    pub scheduled_end_at: Timestamp,
    #[validate(accepted)]
    pub privacy_consent_accepted: bool,
    #[serde(default)]
    pub members: Vec<VisitMemberInput>,
    pub members_json: Option<String>,
    pub letter: Option<UploadedFile>,
    pub photo: Option<UploadedFile>,
}

#[laravel::query]
pub struct TrackingTokenQuery {
    pub token: String,
}

#[derive(Serialize)]
pub struct PublicVisitCreatedResponse {
    pub visit: PublicVisitView,
    pub visit_code: String,
    pub tracking_token: String,
    pub tracking_url: String,
    pub members: Vec<PublicVisitMemberView>,
    pub warnings: Vec<ScheduleWarning>,
}

pub async fn store(
    Params(slug): Params<String>,
    input: ValidRequest<StorePublicVisitInput>,
) -> laravel::Result<Created<PublicVisitCreatedResponse>> {
    rate_limit::attempt(
        &format!("public_visit_submit:{}", input.request().ip()),
        Limit::per_minute(20),
    )
    .await??;

    let clean_slug = slug.trim().to_lowercase();
    let agency = Agency::query()
        .filter(Agency::slug.eq(&clean_slug) & Agency::is_active.eq(true))
        .first()
        .await?
        .or_abort(404)?;

    let (form, _request) = input.into_parts();

    if let Some(ref letter_file) = form.letter {
        validate_uploaded_file(letter_file, AttachmentKind::VisitLetter, "letter")?;
    }
    if let Some(ref photo_file) = form.photo {
        validate_uploaded_file(photo_file, AttachmentKind::VisitPhoto, "photo")?;
    }

    let members_draft = parse_members_input(form.members, form.members_json.as_deref())?;

    let mut errors = InvalidInput::new();
    validate_id_doc_pair(form.id_doc_type, form.id_doc_number.as_deref(), &mut errors);

    if form.party_type == PartyType::Group && agency.require_letter_for_group && form.letter.is_none() {
        errors.add(
            "letter",
            "Lampiran surat permohonan wajib diunggah untuk kunjungan rombongan pada OPD ini.",
        );
    }

    let planned_guest_count = match form.party_type {
        PartyType::Individual => {
            if let Some(count) = form.planned_guest_count
                && count != 1
            {
                errors.add(
                    "planned_guest_count",
                    "Kunjungan individu harus berjumlah tepat 1 tamu.",
                );
            }
            1
        }
        PartyType::Group => {
            let fallback = i32::try_from(members_draft.len()).unwrap_or(2).max(2);
            let count = form.planned_guest_count.unwrap_or(fallback);
            if count < 2 {
                errors.add("planned_guest_count", "Kunjungan rombongan minimal berjumlah 2 tamu.");
            }
            count
        }
    };

    if !errors.is_empty() {
        return Err(errors.into());
    }

    ensure_department_in_agency(agency.id, form.department_id).await?;
    if let Some(loc_id) = form.location_id {
        ensure_location_in_agency(agency.id, loc_id).await?;
    }
    let selected_room = if let Some(room_id) = form.meeting_room_id {
        let room = ensure_meeting_room_in_agency(agency.id, room_id, false).await?;
        if let Some(loc_id) = form.location_id
            && loc_id != room.location_id
        {
            return Err(InvalidInput::new()
                .with(
                    "meeting_room_id",
                    "Ruang Rapat yang dipilih tidak berada pada Lokasi yang dipilih.",
                )
                .into());
        }
        Some(room)
    } else {
        None
    };
    if let Some(host_id) = form.host_user_id {
        ensure_host_in_agency(agency.id, host_id).await?;
    }

    let mut warnings = evaluate_schedule_warnings(
        &agency,
        form.host_user_id,
        form.scheduled_start_at,
        form.scheduled_end_at,
        None,
    )
    .await?;

    if let Some(ref room) = selected_room {
        let mut room_warnings = evaluate_room_schedule_warnings(
            agency.id,
            room,
            planned_guest_count,
            form.scheduled_start_at,
            form.scheduled_end_at,
            None,
        )
        .await?;
        warnings.append(&mut room_warnings);
    }

    let pii_fields = encrypt_and_mask_pii(form.visitor_phone.as_deref(), form.id_doc_number.as_deref())?;
    let tracking_token = pii::generate_tracking_token()?;
    let tracking_token_hash = pii::hash_tracking_token(&tracking_token);
    let now = laravel::now().timestamp();

    let agency_id = agency.id;
    let department_id = form.department_id;
    let location_id = form
        .location_id
        .or_else(|| selected_room.as_ref().map(|r| r.location_id));
    let meeting_room_id = selected_room.as_ref().map(|r| r.id);
    let host_user_id = form.host_user_id;
    let party_type = form.party_type;
    let visitor_name = form.visitor_name.trim().to_owned();
    let visitor_origin = form
        .visitor_origin
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty());
    let visitor_email = form
        .visitor_email
        .map(|v| v.trim().to_lowercase())
        .filter(|v| !v.is_empty());
    let id_doc_type = form.id_doc_type;
    let purpose_category = form.purpose_category.trim().to_owned();
    let purpose_detail = form
        .purpose_detail
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty());
    let scheduled_start_at = form.scheduled_start_at;
    let scheduled_end_at = form.scheduled_end_at;
    let warnings_json = serde_json::to_value(&warnings).unwrap_or_else(|_| json!([]));

    let agency_ref = &agency;
    let token = &tracking_token;

    let (mut visit, created_members, email_jobs, tracking_url) = db::transaction(async |_| {
        let visit_code = generate_unique_visit_code().await?;
        let visit = create!(Visit {
            agency_id,
            department_id,
            location_id,
            meeting_room_id,
            host_user_id,
            visit_code,
            tracking_token_hash: Some(tracking_token_hash),
            visit_kind: VisitKind::Scheduled,
            party_type,
            status: VisitStatus::Submitted,
            is_vip: false,
            vip_tier: None::<crate::models::VipTier>,
            protocol_officer_user_id: None::<Uuid>,
            protocol_notes: None::<String>,
            parking_slot: None::<String>,
            vip_priority_notified_at: None::<Timestamp>,
            visitor_name,
            visitor_origin,
            visitor_phone_enc: pii_fields.visitor_phone_enc,
            visitor_phone_masked: pii_fields.visitor_phone_masked,
            visitor_email,
            id_doc_type,
            id_doc_number_enc: pii_fields.id_doc_number_enc,
            id_doc_number_masked: pii_fields.id_doc_number_masked,
            photo_object_key: None::<String>,
            planned_guest_count,
            actual_guest_count: None::<i32>,
            purpose_category,
            purpose_detail,
            letter_object_key: None::<String>,
            scheduled_start_at: Some(scheduled_start_at),
            scheduled_end_at: Some(scheduled_end_at),
            visitor_badge_number: None::<String>,
            checked_in_at: None::<Timestamp>,
            checked_in_by: None::<Uuid>,
            checked_out_at: None::<Timestamp>,
            checked_out_by: None::<Uuid>,
            privacy_consent_at: now,
            privacy_policy_version: CURRENT_PRIVACY_POLICY_VERSION.to_owned(),
            anonymized_at: None::<Timestamp>,
        })
        .await?;

        let mut created_members = Vec::with_capacity(members_draft.len());
        for member in members_draft {
            let saved = create!(VisitMember {
                visit_id: visit.id,
                agency_id,
                full_name: member.full_name,
                title_or_role: member.title_or_role,
                checked_in: false,
                anonymized_at: None::<Timestamp>,
            })
            .await?;
            created_members.push(saved);
        }

        record_visit_event(
            visit.id,
            agency_id,
            "visit.submitted",
            None,
            None,
            json!({
                "party_type": party_type,
                "planned_guest_count": planned_guest_count,
                "warnings": warnings_json,
            }),
        )
        .await?;

        let tracking_url = format!("/lacak/{}?token={token}", visit.visit_code);
        let email_jobs = notify_visit_submitted(&visit, agency_ref, &tracking_url).await?;

        Ok::<_, laravel::Error>((visit, created_members, email_jobs, tracking_url))
    })
    .await?;

    let mut letter_key: Option<String> = None;
    let mut photo_key: Option<String> = None;

    if let Some(ref letter_file) = form.letter {
        letter_key = Some(
            store_visit_attachment(
                visit.agency_id,
                visit.id,
                AttachmentKind::VisitLetter,
                letter_file,
                "letter",
            )
            .await?,
        );
    }

    if let Some(ref photo_file) = form.photo {
        photo_key = Some(
            store_visit_attachment(
                visit.agency_id,
                visit.id,
                AttachmentKind::VisitPhoto,
                photo_file,
                "photo",
            )
            .await?,
        );
    }

    if letter_key.is_some() || photo_key.is_some() {
        update!(visit {
            letter_object_key: letter_key.or_else(|| visit.letter_object_key.clone()),
            photo_object_key: photo_key.or_else(|| visit.photo_object_key.clone()),
        })
        .await?;
    }

    dispatch_email_jobs(email_jobs).await?;

    let members_view = created_members.into_iter().map(PublicVisitMemberView::from).collect();

    Ok(Created(PublicVisitCreatedResponse {
        visit_code: visit.visit_code.clone(),
        visit: PublicVisitView::from(visit),
        tracking_token,
        tracking_url,
        members: members_view,
        warnings,
    }))
}

pub async fn show(
    Params(code): Params<String>,
    Query(query): Query<TrackingTokenQuery>,
    request: Request,
) -> laravel::Result<Json<PublicVisitDetailResponse>> {
    rate_limit::attempt(&format!("public_visit_track:{}", request.ip()), Limit::per_minute(60)).await??;

    let visit = load_public_visit_by_token(&code, &query.token).await?;
    let detail = build_public_visit_detail(visit).await?;
    Ok(Json(detail))
}
