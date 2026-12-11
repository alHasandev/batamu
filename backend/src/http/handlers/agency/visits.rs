use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::{Dates, Timestamp, ToSpan, civil};
use serde::Serialize;

use crate::domain::schedule::resolve_timezone;
use crate::http::middleware::agency_scope::ScopedAgency;
use crate::models::{
    Agency, IdDocType, PartyType, User, VipTier, Visit, VisitEvent, VisitKind, VisitMember, VisitPolicy, VisitStatus,
};

#[laravel::query]
pub struct AgencyVisitFilters {
    pub status: Option<VisitStatus>,
    pub visit_kind: Option<VisitKind>,
    pub department_id: Option<Uuid>,
    pub location_id: Option<Uuid>,
    pub meeting_room_id: Option<Uuid>,
    pub is_vip: Option<bool>,
    pub date: Option<civil::Date>,
    pub limit: Option<u64>,
    pub search: Option<String>,
}

#[derive(Serialize)]
pub struct AgencyVisitView {
    pub id: Uuid,
    pub agency_id: Uuid,
    pub department_id: Uuid,
    pub location_id: Option<Uuid>,
    pub meeting_room_id: Option<Uuid>,
    pub host_user_id: Option<Uuid>,
    pub visit_code: String,
    pub visit_kind: VisitKind,
    pub party_type: PartyType,
    pub status: VisitStatus,
    pub is_vip: bool,
    pub vip_tier: Option<VipTier>,
    pub protocol_officer_user_id: Option<Uuid>,
    pub protocol_notes: Option<String>,
    pub parking_slot: Option<String>,
    pub vip_priority_notified_at: Option<Timestamp>,
    pub visitor_name: String,
    pub visitor_origin: Option<String>,
    pub visitor_phone_masked: Option<String>,
    pub visitor_email: Option<String>,
    pub id_doc_type: Option<IdDocType>,
    pub id_doc_number_masked: Option<String>,
    pub has_photo: bool,
    pub has_letter: bool,
    pub planned_guest_count: i32,
    pub actual_guest_count: Option<i32>,
    pub purpose_category: String,
    pub purpose_detail: Option<String>,
    pub scheduled_start_at: Option<Timestamp>,
    pub scheduled_end_at: Option<Timestamp>,
    pub visitor_badge_number: Option<String>,
    pub checked_in_at: Option<Timestamp>,
    pub checked_out_at: Option<Timestamp>,
    pub anonymized_at: Option<Timestamp>,
    pub created_at: Timestamp,
}

impl From<Visit> for AgencyVisitView {
    fn from(visit: Visit) -> Self {
        Self {
            id: visit.id,
            agency_id: visit.agency_id,
            department_id: visit.department_id,
            location_id: visit.location_id,
            meeting_room_id: visit.meeting_room_id,
            host_user_id: visit.host_user_id,
            visit_code: visit.visit_code,
            visit_kind: visit.visit_kind,
            party_type: visit.party_type,
            status: visit.status,
            is_vip: visit.is_vip,
            vip_tier: visit.vip_tier,
            protocol_officer_user_id: visit.protocol_officer_user_id,
            protocol_notes: visit.protocol_notes,
            parking_slot: visit.parking_slot,
            vip_priority_notified_at: visit.vip_priority_notified_at,
            visitor_name: visit.visitor_name,
            visitor_origin: visit.visitor_origin,
            visitor_phone_masked: visit.visitor_phone_masked,
            visitor_email: visit.visitor_email,
            id_doc_type: visit.id_doc_type,
            id_doc_number_masked: visit.id_doc_number_masked,
            has_photo: visit.photo_object_key.is_some(),
            has_letter: visit.letter_object_key.is_some(),
            planned_guest_count: visit.planned_guest_count,
            actual_guest_count: visit.actual_guest_count,
            purpose_category: visit.purpose_category,
            purpose_detail: visit.purpose_detail,
            scheduled_start_at: visit.scheduled_start_at,
            scheduled_end_at: visit.scheduled_end_at,
            visitor_badge_number: visit.visitor_badge_number,
            checked_in_at: visit.checked_in_at,
            checked_out_at: visit.checked_out_at,
            anonymized_at: visit.anonymized_at,
            created_at: visit.created_at,
        }
    }
}

#[derive(Serialize)]
pub struct AgencyVisitMemberView {
    pub id: Uuid,
    pub full_name: String,
    pub title_or_role: Option<String>,
    pub checked_in: bool,
    pub anonymized_at: Option<Timestamp>,
}

impl From<VisitMember> for AgencyVisitMemberView {
    fn from(member: VisitMember) -> Self {
        Self {
            id: member.id,
            full_name: member.full_name,
            title_or_role: member.title_or_role,
            checked_in: member.checked_in,
            anonymized_at: member.anonymized_at,
        }
    }
}

#[derive(Serialize)]
pub struct AgencyVisitEventView {
    pub id: Uuid,
    pub event_type: String,
    pub actor_user_id: Option<Uuid>,
    pub note: Option<String>,
    pub metadata_json: serde_json::Value,
    pub created_at: Timestamp,
}

impl From<VisitEvent> for AgencyVisitEventView {
    fn from(event: VisitEvent) -> Self {
        Self {
            id: event.id,
            event_type: event.event_type,
            actor_user_id: event.actor_user_id,
            note: event.note,
            metadata_json: event.metadata_json,
            created_at: event.created_at,
        }
    }
}

#[derive(Serialize)]
pub struct VisitListResponse {
    pub data: Vec<AgencyVisitView>,
}

#[derive(Serialize)]
pub struct VisitDetailResponse {
    pub data: AgencyVisitView,
    pub members: Vec<AgencyVisitMemberView>,
    pub events: Vec<AgencyVisitEventView>,
}

pub async fn build_agency_visit_detail(visit: Visit) -> laravel::Result<VisitDetailResponse> {
    let members = VisitMember::query()
        .filter(VisitMember::visit_id.eq(visit.id) & VisitMember::agency_id.eq(visit.agency_id))
        .order_by(VisitMember::created_at.asc())
        .get()
        .await?
        .into_iter()
        .map(AgencyVisitMemberView::from)
        .collect();

    let events = VisitEvent::query()
        .filter(VisitEvent::visit_id.eq(visit.id) & VisitEvent::agency_id.eq(visit.agency_id))
        .order_by(VisitEvent::created_at.asc())
        .get()
        .await?
        .into_iter()
        .map(AgencyVisitEventView::from)
        .collect();

    Ok(VisitDetailResponse {
        data: AgencyVisitView::from(visit),
        members,
        events,
    })
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(filters): Query<AgencyVisitFilters>,
    request: Request,
) -> laravel::Result<Json<VisitListResponse>> {
    user.authorize(VisitPolicy::view_any, ()).await?;

    let scoped = request.extension::<ScopedAgency>().or_abort(403)?;
    let search = filters.search.as_deref().map(str::trim).filter(|val| !val.is_empty());
    let limit = filters.limit.unwrap_or(50).clamp(1, 200);

    let date_bounds = if let Some(day) = filters.date {
        let agency = Agency::find(scoped.0).await?.or_abort(404)?;
        let tz = resolve_timezone(&agency.operating_hours_json);
        let start_zoned = day.at(0, 0, 0, 0).in_tz(&tz).ok();
        start_zoned.map(|s| {
            let start_ts = s.timestamp();
            let end_ts = s.plus(1.day()).timestamp();
            (start_ts, end_ts)
        })
    } else {
        None
    };

    let visits = Visit::query()
        .filter(Visit::agency_id.eq(scoped.0))
        .when_some(filters.status, |q, status| q.filter(Visit::status.eq(status)))
        .when_some(filters.visit_kind, |q, kind| q.filter(Visit::visit_kind.eq(kind)))
        .when_some(filters.department_id, |q, dept_id| {
            q.filter(Visit::department_id.eq(dept_id))
        })
        .when_some(filters.location_id, |q, loc_id| {
            q.filter(Visit::location_id.eq(Some(loc_id)))
        })
        .when_some(filters.meeting_room_id, |q, room_id| {
            q.filter(Visit::meeting_room_id.eq(Some(room_id)))
        })
        .when_some(filters.is_vip, |q, is_vip| q.filter(Visit::is_vip.eq(is_vip)))
        .when_some(date_bounds, |q, (start_ts, end_ts)| {
            q.filter(
                (Visit::scheduled_start_at.ge(start_ts) & Visit::scheduled_start_at.lt(end_ts))
                    | (Visit::checked_in_at.ge(start_ts) & Visit::checked_in_at.lt(end_ts))
                    | (Visit::scheduled_start_at.is_null()
                        & Visit::checked_in_at.is_null()
                        & Visit::created_at.ge(start_ts)
                        & Visit::created_at.lt(end_ts)),
            )
        })
        .when_some(search, |q, term| {
            q.filter(
                Visit::visit_code.contains(term)
                    | Visit::visitor_name.contains(term)
                    | Visit::visitor_origin.contains(term),
            )
        })
        .latest(Visit::created_at)
        .order_by(Visit::id.desc())
        .limit(limit)
        .get()
        .await?;

    let data = visits.into_iter().map(AgencyVisitView::from).collect();
    Ok(Json(VisitListResponse { data }))
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    Params(visit_id): Params<Uuid>,
    request: Request,
) -> laravel::Result<Json<VisitDetailResponse>> {
    let scoped = request.extension::<ScopedAgency>().or_abort(403)?;
    let visit = Visit::find(visit_id).await?.or_abort(404)?;
    user.authorize(VisitPolicy::view, &visit).await?;
    laravel::abort_if(visit.agency_id != scoped.0, 404)?;

    Ok(Json(build_agency_visit_detail(visit).await?))
}
