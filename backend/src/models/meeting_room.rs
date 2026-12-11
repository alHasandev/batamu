use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde_json::json;

use crate::models::{Agency, Location, User, UserRole};

#[model]
pub struct MeetingRoom {
    pub id: Uuid,
    pub agency_id: Uuid,
    pub location_id: Uuid,
    pub name: String,
    pub code: String,
    pub floor_label: Option<String>,
    #[default]
    pub capacity: i32,
    #[default]
    pub facilities_json: serde_json::Value,
    #[default]
    pub is_vip_only: bool,
    #[default]
    pub is_active: bool,
    #[default]
    pub created_at: Timestamp,
    #[default]
    pub updated_at: Timestamp,

    #[belongs_to]
    pub agency: BelongsTo<Agency>,
    #[belongs_to]
    pub location: BelongsTo<Location>,
}

pub struct MeetingRoomPolicy;

#[policy]
impl MeetingRoomPolicy {
    pub fn view_any(user: &User) -> bool {
        user.is_active
            && user.agency_id.is_some()
            && matches!(
                user.role,
                UserRole::AgencyAdmin | UserRole::ApproverHost | UserRole::Receptionist
            )
    }

    pub fn view(user: &User, room: &MeetingRoom) -> Access {
        if !user.is_active {
            return Access::deny("Akun pengguna tidak aktif.");
        }
        if matches!(user.role, UserRole::SuperAdmin | UserRole::Executive) {
            return Access::deny("Peran ini tidak mengelola master Ruang Rapat OPD.");
        }
        if user.agency_id != Some(room.agency_id) {
            return Access::deny_as_not_found();
        }
        Access::allow()
    }

    pub fn create(user: &User) -> bool {
        user.is_active && user.role == UserRole::AgencyAdmin && user.agency_id.is_some()
    }

    pub fn update(user: &User, room: &MeetingRoom) -> Access {
        Self::manage_admin(user, room)
    }

    pub fn delete(user: &User, room: &MeetingRoom) -> Access {
        Self::manage_admin(user, room)
    }
}

impl MeetingRoomPolicy {
    fn manage_admin(user: &User, room: &MeetingRoom) -> Access {
        if !user.is_active {
            return Access::deny("Akun pengguna tidak aktif.");
        }
        if user.agency_id != Some(room.agency_id) {
            return Access::deny_as_not_found();
        }
        if user.role != UserRole::AgencyAdmin {
            return Access::deny("Hanya Admin OPD yang dapat mengelola Ruang Rapat.");
        }
        Access::allow()
    }
}

#[factory(MeetingRoom)]
pub struct MeetingRoomFactory;

impl MeetingRoomFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<MeetingRoom> {
        create!(MeetingRoom {
            agency: Agency::factory(),
            location: Location::factory(),
            name: format!("Ruang Rapat {}", fake.number(1..=99)),
            code: format!("RR-{}", fake.unique().alphanumeric(6).to_uppercase()),
            floor_label: Some("Lantai 2".to_owned()),
            capacity: 15,
            facilities_json: json!(["Proyektor", "Audio Konferensi"]),
            is_vip_only: false,
            is_active: true,
        })
    }

    pub fn for_agency_location(self, agency: &Agency, location: &Location) -> Self {
        let agency_id = agency.id;
        let location_id = location.id;
        self.state(move |room, _| room.agency_id(agency_id).location_id(location_id))
    }

    pub fn vip_only(self) -> Self {
        self.state(|room, _| room.is_vip_only(true))
    }
}
