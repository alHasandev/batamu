pub mod agencies;
pub mod visit_cancellations;
pub mod visit_qr_passes;
pub mod visit_reschedule_confirmations;
pub mod visit_surveys;
pub mod visits;

use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::domain::ikm::grade_and_label_for_ikm;
use crate::domain::visit_state;
use crate::models::{
    Agency, Department, IdDocType, Location, MeetingRoom, PartyType, SurveyChannel, User, Visit, VisitEvent, VisitKind,
    VisitMember, VisitStatus, VisitSurvey,
};
use crate::services::pii;

#[derive(Serialize)]
pub struct PublicAgencySummary {
    pub id: Uuid,
    pub slug: String,
    pub name: String,
    pub short_name: String,
    pub logo_object_key: Option<String>,
    pub operating_hours_json: serde_json::Value,
    pub require_letter_for_group: bool,
    pub use_visitor_badge: bool,
}

impl From<Agency> for PublicAgencySummary {
    fn from(agency: Agency) -> Self {
        Self {
            id: agency.id,
            slug: agency.slug,
            name: agency.name,
            short_name: agency.short_name,
            logo_object_key: agency.logo_object_key,
            operating_hours_json: agency.operating_hours_json,
            require_letter_for_group: agency.require_letter_for_group,
            use_visitor_badge: agency.use_visitor_badge,
        }
    }
}

#[derive(Serialize)]
pub struct PublicDepartmentItem {
    pub id: Uuid,
    pub parent_id: Option<Uuid>,
    pub name: String,
    pub code: String,
}

impl From<Department> for PublicDepartmentItem {
    fn from(dept: Department) -> Self {
        Self {
            id: dept.id,
            parent_id: dept.parent_id,
            name: dept.name,
            code: dept.code,
        }
    }
}

#[derive(Serialize)]
pub struct PublicLocationItem {
    pub id: Uuid,
    pub name: String,
    pub address: Option<String>,
}

impl From<Location> for PublicLocationItem {
    fn from(loc: Location) -> Self {
        Self {
            id: loc.id,
            name: loc.name,
            address: loc.address,
        }
    }
}

#[derive(Serialize)]
pub struct PublicMeetingRoomItem {
    pub id: Uuid,
    pub location_id: Uuid,
    pub name: String,
    pub code: String,
    pub floor_label: Option<String>,
    pub capacity: i32,
    pub facilities_json: serde_json::Value,
}

impl From<MeetingRoom> for PublicMeetingRoomItem {
    fn from(room: MeetingRoom) -> Self {
        Self {
            id: room.id,
            location_id: room.location_id,
            name: room.name,
            code: room.code,
            floor_label: room.floor_label,
            capacity: room.capacity,
            facilities_json: room.facilities_json,
        }
    }
}

#[derive(Serialize)]
pub struct PublicHostItem {
    pub id: Uuid,
    pub department_id: Option<Uuid>,
    pub full_name: String,
    pub job_title: Option<String>,
}

impl From<User> for PublicHostItem {
    fn from(user: User) -> Self {
        Self {
            id: user.id,
            department_id: user.department_id,
            full_name: user.full_name,
            job_title: user.job_title,
        }
    }
}

#[derive(Serialize)]
pub struct PublicVisitMemberView {
    pub id: Uuid,
    pub full_name: String,
    pub title_or_role: Option<String>,
    pub checked_in: bool,
}

impl From<VisitMember> for PublicVisitMemberView {
    fn from(member: VisitMember) -> Self {
        Self {
            id: member.id,
            full_name: member.full_name,
            title_or_role: member.title_or_role,
            checked_in: member.checked_in,
        }
    }
}

#[derive(Serialize)]
pub struct PublicVisitEventView {
    pub id: Uuid,
    pub event_type: String,
    pub note: Option<String>,
    pub metadata_json: serde_json::Value,
    pub created_at: Timestamp,
}

impl From<VisitEvent> for PublicVisitEventView {
    fn from(event: VisitEvent) -> Self {
        Self {
            id: event.id,
            event_type: event.event_type,
            note: event.note,
            metadata_json: event.metadata_json,
            created_at: event.created_at,
        }
    }
}

#[derive(Serialize)]
pub struct PublicVisitView {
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
    pub created_at: Timestamp,
}

impl From<Visit> for PublicVisitView {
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
            created_at: visit.created_at,
        }
    }
}

#[derive(Serialize)]
pub struct PublicVisitSurveyView {
    pub id: Uuid,
    pub u1_persyaratan: i16,
    pub u2_prosedur: i16,
    pub u3_waktu: i16,
    pub u4_biaya: i16,
    pub u5_produk: i16,
    pub u6_kompetensi: i16,
    pub u7_perilaku: i16,
    pub u8_pengaduan: i16,
    pub u9_sarana: i16,
    pub nrr_score: f64,
    pub ikm_value: f64,
    pub service_grade: String,
    pub service_label: String,
    pub feedback_comment: Option<String>,
    pub submitted_channel: SurveyChannel,
    pub submitted_at: Timestamp,
}

impl From<VisitSurvey> for PublicVisitSurveyView {
    fn from(s: VisitSurvey) -> Self {
        let (_, label) = grade_and_label_for_ikm(s.ikm_value);
        Self {
            id: s.id,
            u1_persyaratan: s.u1_persyaratan,
            u2_prosedur: s.u2_prosedur,
            u3_waktu: s.u3_waktu,
            u4_biaya: s.u4_biaya,
            u5_produk: s.u5_produk,
            u6_kompetensi: s.u6_kompetensi,
            u7_perilaku: s.u7_perilaku,
            u8_pengaduan: s.u8_pengaduan,
            u9_sarana: s.u9_sarana,
            nrr_score: s.nrr_score,
            ikm_value: s.ikm_value,
            service_grade: s.service_grade,
            service_label: label.to_owned(),
            feedback_comment: s.feedback_comment,
            submitted_channel: s.submitted_channel,
            submitted_at: s.submitted_at,
        }
    }
}

#[derive(Serialize)]
pub struct PublicVisitDetailResponse {
    pub data: PublicVisitView,
    pub agency: PublicAgencySummary,
    pub department: Option<PublicDepartmentItem>,
    pub location: Option<PublicLocationItem>,
    pub meeting_room: Option<PublicMeetingRoomItem>,
    pub host: Option<PublicHostItem>,
    pub members: Vec<PublicVisitMemberView>,
    pub events: Vec<PublicVisitEventView>,
    pub can_confirm_reschedule: bool,
    pub can_cancel: bool,
    pub has_qr_pass: bool,
    pub survey_eligible: bool,
    pub survey: Option<PublicVisitSurveyView>,
}

#[laravel::query]
pub struct OptionalTrackingTokenQuery {
    pub token: Option<String>,
}

pub async fn load_public_visit_by_token(code: &str, token: &str) -> laravel::Result<Visit> {
    let normalized_code = code.trim().to_uppercase();
    let trimmed_token = token.trim();

    if normalized_code.is_empty() || trimmed_token.is_empty() {
        laravel::abort!(404, "Kunjungan tidak ditemukan.");
    }

    let Some(visit) = Visit::query()
        .filter(Visit::visit_code.eq(&normalized_code))
        .first()
        .await?
    else {
        laravel::abort!(404, "Kunjungan tidak ditemukan.");
    };

    let Some(expected_hash) = visit.tracking_token_hash.as_deref() else {
        laravel::abort!(404, "Kunjungan tidak ditemukan.");
    };

    if !pii::verify_tracking_token(trimmed_token, expected_hash) {
        laravel::abort!(404, "Kunjungan tidak ditemukan.");
    }

    Ok(visit)
}

pub async fn build_public_visit_detail(visit: Visit) -> laravel::Result<PublicVisitDetailResponse> {
    let agency = Agency::find(visit.agency_id).await?.or_abort(404)?;

    let department = Department::query()
        .filter(Department::id.eq(visit.department_id) & Department::agency_id.eq(visit.agency_id))
        .first()
        .await?
        .map(PublicDepartmentItem::from);

    let location = if let Some(location_id) = visit.location_id {
        Location::query()
            .filter(Location::id.eq(location_id) & Location::agency_id.eq(visit.agency_id))
            .first()
            .await?
            .map(PublicLocationItem::from)
    } else {
        None
    };

    let meeting_room = if let Some(room_id) = visit.meeting_room_id {
        MeetingRoom::query()
            .filter(MeetingRoom::id.eq(room_id) & MeetingRoom::agency_id.eq(visit.agency_id))
            .first()
            .await?
            .map(PublicMeetingRoomItem::from)
    } else {
        None
    };

    let host = if let Some(host_id) = visit.host_user_id {
        User::query()
            .filter(User::id.eq(host_id) & User::agency_id.eq(Some(visit.agency_id)))
            .first()
            .await?
            .map(PublicHostItem::from)
    } else {
        None
    };

    let members = VisitMember::query()
        .filter(VisitMember::visit_id.eq(visit.id) & VisitMember::agency_id.eq(visit.agency_id))
        .order_by(VisitMember::created_at.asc())
        .get()
        .await?
        .into_iter()
        .map(PublicVisitMemberView::from)
        .collect();

    let events = VisitEvent::query()
        .filter(VisitEvent::visit_id.eq(visit.id) & VisitEvent::agency_id.eq(visit.agency_id))
        .order_by(VisitEvent::created_at.asc())
        .get()
        .await?
        .into_iter()
        .map(PublicVisitEventView::from)
        .collect();

    let survey = VisitSurvey::query()
        .filter(VisitSurvey::visit_id.eq(visit.id) & VisitSurvey::agency_id.eq(visit.agency_id))
        .first()
        .await?
        .map(PublicVisitSurveyView::from);

    let can_confirm_reschedule = visit.status == VisitStatus::Rescheduled;
    let can_cancel = matches!(
        visit.status,
        VisitStatus::Submitted | VisitStatus::Rescheduled | VisitStatus::Approved
    );
    let has_qr_pass = visit_state::can_issue_qr_pass(visit.status);
    let survey_eligible = matches!(
        visit.status,
        VisitStatus::CheckedOut | VisitStatus::AutoClosedUnreported
    );

    Ok(PublicVisitDetailResponse {
        data: PublicVisitView::from(visit),
        agency: PublicAgencySummary::from(agency),
        department,
        location,
        meeting_room,
        host,
        members,
        events,
        can_confirm_reschedule,
        can_cancel,
        has_qr_pass,
        survey_eligible,
        survey,
    })
}
