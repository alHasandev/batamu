use laravel::db;
use laravel::model::update;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::{Sometimes, ValidRequest};
use serde_json::json;

use crate::actions::audit::{AuditEntry, record_audit_log};
use crate::actions::notifications::{dispatch_email_jobs, notify_vip_protocol_alert};
use crate::actions::visits::{ensure_meeting_room_in_agency, ensure_protocol_officer_in_agency, record_visit_event};
use crate::domain::schedule::find_meeting_room_conflicts;
use crate::http::handlers::agency::visits::{VisitDetailResponse, build_agency_visit_detail};
use crate::http::middleware::agency_scope::ScopedAgency;
use crate::models::{Agency, User, VipTier, Visit, VisitPolicy, VisitStatus};

#[laravel::input]
#[validate(anyone)]
pub struct UpdateVisitProtocolInput {
    pub is_vip: Sometimes<bool>,
    pub vip_tier: Sometimes<Option<VipTier>>,
    pub protocol_officer_user_id: Sometimes<Option<Uuid>>,
    #[validate(max_length(1000))]
    pub protocol_notes: Sometimes<Option<String>>,
    #[validate(max_length(120))]
    pub parking_slot: Sometimes<Option<String>>,
    pub meeting_room_id: Sometimes<Option<Uuid>>,
    pub force_room_conflict: Option<bool>,
    pub notify_priority: Option<bool>,
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    Params(visit_id): Params<Uuid>,
    input: ValidRequest<UpdateVisitProtocolInput>,
) -> laravel::Result<Json<VisitDetailResponse>> {
    let scoped_id = input.request().extension::<ScopedAgency>().or_abort(403)?.0;
    let mut visit = Visit::find(visit_id).await?.or_abort(404)?;
    user.authorize(VisitPolicy::decide, &visit).await?;
    laravel::abort_if(visit.agency_id != scoped_id, 404)?;

    let (form, req) = input.into_parts();

    let next_is_vip = match form.is_vip {
        Sometimes::Present(v) => v,
        Sometimes::Missing => visit.is_vip,
    };

    let next_vip_tier = if !next_is_vip {
        None
    } else {
        match form.vip_tier {
            Sometimes::Present(v) => v.or(Some(VipTier::VipPimpinan)),
            Sometimes::Missing => visit.vip_tier.or(Some(VipTier::VipPimpinan)),
        }
    };

    let next_protocol_officer = if !next_is_vip {
        None
    } else {
        match form.protocol_officer_user_id {
            Sometimes::Present(Some(uid)) => {
                ensure_protocol_officer_in_agency(scoped_id, uid).await?;
                Some(uid)
            }
            Sometimes::Present(None) => None,
            Sometimes::Missing => visit.protocol_officer_user_id,
        }
    };

    let next_protocol_notes = match form.protocol_notes {
        Sometimes::Present(opt) => opt
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        Sometimes::Missing => visit.protocol_notes.clone(),
    };

    let next_parking_slot = match form.parking_slot {
        Sometimes::Present(opt) => opt
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        Sometimes::Missing => visit.parking_slot.clone(),
    };

    let mut resolved_room = None;
    let next_room_id = match form.meeting_room_id {
        Sometimes::Present(Some(room_id)) => {
            let room = ensure_meeting_room_in_agency(scoped_id, room_id, true).await?;
            if matches!(visit.status, VisitStatus::Approved | VisitStatus::CheckedIn)
                && let (Some(start), Some(end)) = (visit.scheduled_start_at, visit.scheduled_end_at)
                && !form.force_room_conflict.unwrap_or(false)
            {
                let conflicts =
                    find_meeting_room_conflicts(scoped_id, room.id, start, end, Some(visit.id), true).await?;
                if !conflicts.is_empty() {
                    let codes: Vec<String> = conflicts.into_iter().map(|c| c.visit_code).collect();
                    laravel::abort!(
                        409,
                        "Ruang Rapat {} sudah dibooking pada jam tersebut ({}).",
                        room.name,
                        codes.join(", ")
                    );
                }
            }
            resolved_room = Some(room.clone());
            Some(room.id)
        }
        Sometimes::Present(None) => None,
        Sometimes::Missing => visit.meeting_room_id,
    };

    let next_location_id = resolved_room.as_ref().map(|r| r.location_id).or(visit.location_id);

    let should_notify = next_is_vip && (form.notify_priority.unwrap_or(visit.vip_priority_notified_at.is_none()));
    let next_notified_at = if should_notify {
        Some(laravel::now().timestamp())
    } else {
        visit.vip_priority_notified_at
    };

    let agency = Agency::find(scoped_id).await?.or_abort(404)?;
    let room_name = if let Some(ref r) = resolved_room {
        Some(r.name.clone())
    } else if let Some(rid) = next_room_id {
        crate::models::MeetingRoom::find(rid).await?.map(|r| r.name)
    } else {
        None
    };

    let email_jobs = db::transaction(async |_| {
        update!(visit {
            is_vip: next_is_vip,
            vip_tier: next_vip_tier,
            protocol_officer_user_id: next_protocol_officer,
            protocol_notes: next_protocol_notes,
            parking_slot: next_parking_slot,
            meeting_room_id: next_room_id,
            location_id: next_location_id,
            vip_priority_notified_at: next_notified_at,
        })
        .await?;

        record_visit_event(
            visit.id,
            visit.agency_id,
            "visit.vip_protocol_updated",
            Some(user.id),
            visit.protocol_notes.clone(),
            json!({
                "is_vip": visit.is_vip,
                "vip_tier": visit.vip_tier,
                "protocol_officer_user_id": visit.protocol_officer_user_id,
                "parking_slot": visit.parking_slot,
                "meeting_room_id": visit.meeting_room_id,
            }),
        )
        .await?;

        record_audit_log(AuditEntry::from_request(
            Some(&req),
            Some(scoped_id),
            Some(user.id),
            "visit.vip_protocol_updated",
            "visit",
            Some(visit.id),
            json!({
                "visit_code": visit.visit_code,
                "is_vip": visit.is_vip,
                "vip_tier": visit.vip_tier,
                "meeting_room_id": visit.meeting_room_id,
                "notify_priority": should_notify,
            }),
        ))
        .await?;

        if should_notify {
            notify_vip_protocol_alert(&visit, &agency, room_name.as_deref(), Some(user.id)).await
        } else {
            Ok(Vec::new())
        }
    })
    .await?;

    dispatch_email_jobs(email_jobs).await?;

    Ok(Json(build_agency_visit_detail(visit).await?))
}
