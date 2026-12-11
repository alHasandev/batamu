use laravel::db;
use laravel::model::update;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::ValidRequest;
use serde_json::json;

use crate::actions::notifications::{dispatch_email_jobs, notify_vip_protocol_alert, notify_visit_approved};
use crate::actions::visits::{
    ensure_location_in_agency, ensure_meeting_room_in_agency, ensure_protocol_officer_in_agency, record_visit_event,
};
use crate::domain::schedule::find_meeting_room_conflicts;
use crate::domain::visit_state::{self, VisitTransition};
use crate::http::handlers::agency::visits::{VisitDetailResponse, build_agency_visit_detail};
use crate::http::middleware::agency_scope::ScopedAgency;
use crate::models::{Agency, MeetingRoom, User, VipTier, Visit, VisitPolicy};

#[laravel::input]
#[validate(anyone)]
pub struct ApproveVisitInput {
    pub location_id: Option<Uuid>,
    pub meeting_room_id: Option<Uuid>,
    pub force_room_conflict: Option<bool>,
    pub is_vip: Option<bool>,
    pub vip_tier: Option<VipTier>,
    pub protocol_officer_user_id: Option<Uuid>,
    #[validate(max_length(1000))]
    pub protocol_notes: Option<String>,
    #[validate(max_length(120))]
    pub parking_slot: Option<String>,
    #[validate(max_length(500))]
    pub note: Option<String>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params(visit_id): Params<Uuid>,
    input: ValidRequest<ApproveVisitInput>,
) -> laravel::Result<Json<VisitDetailResponse>> {
    let scoped_id = input.request().extension::<ScopedAgency>().or_abort(403)?.0;
    let mut visit = Visit::find(visit_id).await?.or_abort(404)?;
    user.authorize(VisitPolicy::decide, &visit).await?;
    laravel::abort_if(visit.agency_id != scoped_id, 404)?;

    let next_status = match visit_state::transition(visit.status, VisitTransition::Approve) {
        Ok(status) => status,
        Err(err) => laravel::abort!(409, "{err}"),
    };

    let (form, _req) = input.into_parts();

    let mut selected_room: Option<MeetingRoom> = None;
    let next_room_id = if let Some(room_id) = form.meeting_room_id {
        let room = ensure_meeting_room_in_agency(scoped_id, room_id, true).await?;
        selected_room = Some(room);
        Some(room_id)
    } else {
        visit.meeting_room_id
    };

    if let Some(rid) = next_room_id
        && let (Some(start), Some(end)) = (visit.scheduled_start_at, visit.scheduled_end_at)
        && !form.force_room_conflict.unwrap_or(false)
    {
        let conflicts = find_meeting_room_conflicts(scoped_id, rid, start, end, Some(visit.id), true).await?;
        if !conflicts.is_empty() {
            let room_label = match selected_room.as_ref() {
                Some(r) => r.name.clone(),
                None => MeetingRoom::find(rid)
                    .await?
                    .map_or_else(|| "Ruang Rapat".to_owned(), |r| r.name),
            };
            let codes: Vec<String> = conflicts.into_iter().map(|c| c.visit_code).collect();
            laravel::abort!(
                409,
                "{room_label} sudah dibooking pada jam tersebut ({}).",
                codes.join(", ")
            );
        }
    }

    let next_location_id = if let Some(ref room) = selected_room {
        Some(room.location_id)
    } else if let Some(loc_id) = form.location_id {
        ensure_location_in_agency(scoped_id, loc_id).await?;
        Some(loc_id)
    } else {
        visit.location_id
    };

    let next_is_vip = form.is_vip.unwrap_or(visit.is_vip);
    let next_vip_tier = if next_is_vip {
        form.vip_tier.or(visit.vip_tier).or(Some(VipTier::VipPimpinan))
    } else {
        None
    };

    let next_protocol_officer = if next_is_vip {
        if let Some(uid) = form.protocol_officer_user_id {
            ensure_protocol_officer_in_agency(scoped_id, uid).await?;
            Some(uid)
        } else {
            visit.protocol_officer_user_id
        }
    } else {
        None
    };

    let next_protocol_notes = if next_is_vip {
        form.protocol_notes
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
            .or_else(|| visit.protocol_notes.clone())
    } else {
        None
    };

    let next_parking_slot = if next_is_vip {
        form.parking_slot
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
            .or_else(|| visit.parking_slot.clone())
    } else {
        None
    };

    let should_send_vip_alert = next_is_vip && visit.vip_priority_notified_at.is_none();
    let next_vip_notified_at = if should_send_vip_alert {
        Some(laravel::now().timestamp())
    } else {
        visit.vip_priority_notified_at
    };

    let clean_note = form
        .note
        .as_deref()
        .map(str::trim)
        .filter(|val| !val.is_empty())
        .map(str::to_owned);

    let agency = Agency::find(scoped_id).await?.or_abort(404)?;
    let room_name = if let Some(ref r) = selected_room {
        Some(r.name.clone())
    } else if let Some(rid) = next_room_id {
        MeetingRoom::find(rid).await?.map(|r| r.name)
    } else {
        None
    };

    let email_jobs = db::transaction(async |_| {
        update!(visit {
            status: next_status,
            location_id: next_location_id,
            meeting_room_id: next_room_id,
            is_vip: next_is_vip,
            vip_tier: next_vip_tier,
            protocol_officer_user_id: next_protocol_officer,
            protocol_notes: next_protocol_notes,
            parking_slot: next_parking_slot,
            vip_priority_notified_at: next_vip_notified_at,
        })
        .await?;

        record_visit_event(
            visit.id,
            visit.agency_id,
            "visit.approved",
            Some(user.id),
            clean_note,
            json!({
                "location_id": next_location_id,
                "meeting_room_id": next_room_id,
                "is_vip": next_is_vip,
                "vip_tier": next_vip_tier,
            }),
        )
        .await?;

        let mut jobs = notify_visit_approved(&visit, &agency, user.id).await?;
        if should_send_vip_alert {
            let mut vip_jobs = notify_vip_protocol_alert(&visit, &agency, room_name.as_deref(), Some(user.id)).await?;
            jobs.append(&mut vip_jobs);
        }
        Ok::<_, laravel::Error>(jobs)
    })
    .await?;

    dispatch_email_jobs(email_jobs).await?;

    Ok(Json(build_agency_visit_detail(visit).await?))
}
