use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::Enum;
use laravel::str::Uuid;
use laravel::time::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};

use crate::models::{Agency, Department, Location, MeetingRoom, User, UserRole, VisitEvent, VisitMember};
use crate::services::pii;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum VisitKind {
    Scheduled,
    WalkIn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PartyType {
    Individual,
    Group,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum VisitStatus {
    Submitted,
    Approved,
    Rejected,
    Rescheduled,
    CheckedIn,
    CheckedOut,
    AutoClosedUnreported,
    Cancelled,
    Expired,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum IdDocType {
    Ktp,
    Sim,
    Paspor,
    KartuPegawai,
    Lainnya,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum VipTier {
    Vvip,
    VipPimpinan,
    VipTamuNegara,
    VipMitra,
}

#[model]
pub struct Visit {
    pub id: Uuid,
    pub agency_id: Uuid,
    pub department_id: Uuid,
    pub location_id: Option<Uuid>,
    pub meeting_room_id: Option<Uuid>,
    pub host_user_id: Option<Uuid>,
    pub visit_code: String,
    #[serde(skip)]
    pub tracking_token_hash: Option<String>,
    pub visit_kind: VisitKind,
    pub party_type: PartyType,
    pub status: VisitStatus,
    #[default]
    pub is_vip: bool,
    pub vip_tier: Option<VipTier>,
    pub protocol_officer_user_id: Option<Uuid>,
    pub protocol_notes: Option<String>,
    pub parking_slot: Option<String>,
    pub vip_priority_notified_at: Option<Timestamp>,
    pub visitor_name: String,
    pub visitor_origin: Option<String>,
    #[serde(skip)]
    pub visitor_phone_enc: Option<Vec<u8>>,
    pub visitor_phone_masked: Option<String>,
    pub visitor_email: Option<String>,
    pub id_doc_type: Option<IdDocType>,
    #[serde(skip)]
    pub id_doc_number_enc: Option<Vec<u8>>,
    pub id_doc_number_masked: Option<String>,
    pub photo_object_key: Option<String>,
    #[default]
    pub planned_guest_count: i32,
    pub actual_guest_count: Option<i32>,
    pub purpose_category: String,
    pub purpose_detail: Option<String>,
    pub letter_object_key: Option<String>,
    pub scheduled_start_at: Option<Timestamp>,
    pub scheduled_end_at: Option<Timestamp>,
    pub visitor_badge_number: Option<String>,
    pub checked_in_at: Option<Timestamp>,
    pub checked_in_by: Option<Uuid>,
    pub checked_out_at: Option<Timestamp>,
    pub checked_out_by: Option<Uuid>,
    pub privacy_consent_at: Timestamp,
    pub privacy_policy_version: String,
    pub anonymized_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub agency: BelongsTo<Agency>,
    #[belongs_to]
    pub department: BelongsTo<Department>,
    #[belongs_to]
    pub location: BelongsTo<Option<Location>>,
    #[belongs_to]
    pub meeting_room: BelongsTo<Option<MeetingRoom>>,
    #[belongs_to(foreign_key = "host_user_id")]
    pub host: BelongsTo<Option<User>>,
    #[belongs_to(foreign_key = "protocol_officer_user_id")]
    pub protocol_officer: BelongsTo<Option<User>>,
    #[has_many]
    pub members: HasMany<VisitMember>,
    #[has_many]
    pub events: HasMany<VisitEvent>,
}

pub struct VisitPolicy;

#[policy]
impl VisitPolicy {
    pub fn view_any(user: &User) -> bool {
        user.is_active
            && user.agency_id.is_some()
            && matches!(
                user.role,
                UserRole::AgencyAdmin | UserRole::ApproverHost | UserRole::Receptionist
            )
    }

    pub fn view(user: &User, visit: &Visit) -> Access {
        Self::check_agency_operational_access(user, visit)
    }

    pub fn view_attachment(user: &User, visit: &Visit) -> Access {
        Self::check_agency_operational_access(user, visit)
    }

    /// Only `agency_admin` inside the exact owning OPD may unmask raw PII (plus mandatory Audit Log).
    /// `super_admin` and `executive` are always denied (`403`); cross-OPD callers receive `404`.
    pub fn unmask_pii(user: &User, visit: &Visit) -> Access {
        if !user.is_active {
            return Access::deny("Akun pengguna tidak aktif.");
        }
        if user.role == UserRole::SuperAdmin {
            return Access::deny("Super Admin tidak diperbolehkan mengakses PII mentah tamu.");
        }
        if user.role == UserRole::Executive && user.agency_id.is_none() {
            return Access::deny("Pimpinan Portal Induk hanya mengakses data agregat tanpa PII mentah.");
        }
        if user.agency_id != Some(visit.agency_id) {
            return Access::deny_as_not_found();
        }
        if user.role != UserRole::AgencyAdmin {
            return Access::deny("Hanya Admin OPD yang dapat membuka masking PII tamu.");
        }
        Access::allow()
    }

    pub fn decide(user: &User, visit: &Visit) -> Access {
        let base = Self::check_agency_operational_access(user, visit);
        if !base.allowed() {
            return base;
        }
        if matches!(user.role, UserRole::AgencyAdmin | UserRole::ApproverHost) {
            Access::allow()
        } else {
            Access::deny("Hanya Admin OPD atau Penyetuju/Tuan Rumah yang dapat memproses persetujuan.")
        }
    }

    pub fn check_in_out(user: &User, visit: &Visit) -> Access {
        let base = Self::check_agency_operational_access(user, visit);
        if !base.allowed() {
            return base;
        }
        if matches!(user.role, UserRole::AgencyAdmin | UserRole::Receptionist) {
            Access::allow()
        } else {
            Access::deny("Hanya Resepsionis atau Admin OPD yang dapat melakukan check-in/check-out.")
        }
    }

    pub fn create_walk_in(user: &User) -> bool {
        user.is_active
            && user.agency_id.is_some()
            && matches!(user.role, UserRole::AgencyAdmin | UserRole::Receptionist)
    }
}

impl VisitPolicy {
    fn check_agency_operational_access(user: &User, visit: &Visit) -> Access {
        if !user.is_active {
            return Access::deny("Akun pengguna tidak aktif.");
        }
        if user.role == UserRole::SuperAdmin {
            return Access::deny("Super Admin tidak diperbolehkan mengakses PII maupun detail kunjungan OPD.");
        }
        if user.role == UserRole::Executive {
            return Access::deny("Peran pimpinan hanya dapat mengakses statistik agregat tanpa data individu.");
        }
        if user.agency_id != Some(visit.agency_id) {
            return Access::deny_as_not_found();
        }
        Access::allow()
    }
}

#[factory(Visit)]
pub struct VisitFactory;

impl VisitFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Visit> {
        let cipher = pii::PiiCipher::from_config().expect("PII encryption key must be configured");
        let phone = "081234567890";
        let nik = "3273010101900001";
        let tracking_token = pii::generate_tracking_token().expect("OS RNG must generate token");
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);
        let start = fake.future(1.day());
        let end = start + 1.hour();

        create!(Visit {
            agency: Agency::factory(),
            department: Department::factory(),
            location_id: None::<Uuid>,
            meeting_room_id: None::<Uuid>,
            host_user_id: None::<Uuid>,
            visit_code: format!(
                "BJM-209901{:04}",
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ),
            tracking_token_hash: Some(pii::hash_tracking_token(&tracking_token)),
            visit_kind: VisitKind::Scheduled,
            party_type: PartyType::Individual,
            status: VisitStatus::Submitted,
            is_vip: false,
            vip_tier: None::<VipTier>,
            protocol_officer_user_id: None::<Uuid>,
            protocol_notes: None::<String>,
            parking_slot: None::<String>,
            vip_priority_notified_at: None::<Timestamp>,
            visitor_name: fake.name(),
            visitor_origin: Some(fake.company()),
            visitor_phone_enc: Some(cipher.encrypt_str(phone).expect("encrypt phone")),
            visitor_phone_masked: Some(pii::mask_phone(phone)),
            visitor_email: Some(fake.email()),
            id_doc_type: Some(IdDocType::Ktp),
            id_doc_number_enc: Some(cipher.encrypt_str(nik).expect("encrypt nik")),
            id_doc_number_masked: Some(pii::mask_id_doc_number(nik)),
            photo_object_key: None::<String>,
            actual_guest_count: None::<i32>,
            purpose_category: "Koordinasi".to_owned(),
            purpose_detail: Some("Konsultasi teknis layanan".to_owned()),
            letter_object_key: None::<String>,
            scheduled_start_at: Some(start),
            scheduled_end_at: Some(end),
            visitor_badge_number: None::<String>,
            checked_in_at: None::<Timestamp>,
            checked_in_by: None::<Uuid>,
            checked_out_at: None::<Timestamp>,
            checked_out_by: None::<Uuid>,
            privacy_consent_at: laravel::now(),
            privacy_policy_version: "2026-v1".to_owned(),
            anonymized_at: None::<Timestamp>,
        })
    }

    pub fn for_agency_department(self, agency: &Agency, department: &Department) -> Self {
        let agency_id = agency.id;
        let department_id = department.id;
        self.state(move |visit, _| visit.agency_id(agency_id).department_id(department_id))
    }

    pub fn with_pii(self, phone: &str, id_doc_number: &str) -> Self {
        let phone = phone.to_owned();
        let id_doc_number = id_doc_number.to_owned();
        self.state(move |visit, _| {
            let cipher = pii::PiiCipher::from_config().expect("PII encryption key must be configured");
            visit
                .visitor_phone_enc(Some(cipher.encrypt_str(&phone).expect("encrypt phone")))
                .visitor_phone_masked(Some(pii::mask_phone(&phone)))
                .id_doc_number_enc(Some(cipher.encrypt_str(&id_doc_number).expect("encrypt id doc")))
                .id_doc_number_masked(Some(pii::mask_id_doc_number(&id_doc_number)))
        })
    }

    pub fn status(self, status: VisitStatus) -> Self {
        self.state(move |visit, _| visit.status(status))
    }

    pub fn for_host(self, host: &User) -> Self {
        let host_id = host.id;
        self.state(move |visit, _| visit.host_user_id(Some(host_id)))
    }

    pub fn for_location(self, location: &Location) -> Self {
        let location_id = location.id;
        self.state(move |visit, _| visit.location_id(Some(location_id)))
    }

    pub fn party_type(self, party_type: PartyType) -> Self {
        self.state(move |visit, _| visit.party_type(party_type))
    }

    pub fn visit_kind(self, visit_kind: VisitKind) -> Self {
        self.state(move |visit, _| visit.visit_kind(visit_kind))
    }

    pub fn scheduled_window(self, start: Timestamp, end: Timestamp) -> Self {
        self.state(move |visit, _| visit.scheduled_start_at(Some(start)).scheduled_end_at(Some(end)))
    }
}
