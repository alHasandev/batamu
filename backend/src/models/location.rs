use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::models::{Agency, User, UserRole};

#[model]
pub struct Location {
    pub id: Uuid,
    pub agency_id: Uuid,
    pub name: String,
    pub address: Option<String>,
    #[serde(skip)]
    pub kiosk_pin_hash: Option<String>,
    #[default]
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub agency: BelongsTo<Agency>,
}

pub struct LocationPolicy;

#[policy]
impl LocationPolicy {
    pub fn view_any(user: &User) -> bool {
        user.is_active && user.role != UserRole::SuperAdmin && user.agency_id.is_some()
    }

    pub fn view(user: &User, location: &Location) -> Access {
        Self::check_read(user, location.agency_id)
    }

    pub fn create(user: &User) -> bool {
        user.is_active && user.role == UserRole::AgencyAdmin && user.agency_id.is_some()
    }

    pub fn update(user: &User, location: &Location) -> Access {
        Self::check_manage(user, location.agency_id)
    }

    pub fn delete(user: &User, location: &Location) -> Access {
        Self::check_manage(user, location.agency_id)
    }
}

impl LocationPolicy {
    fn check_read(user: &User, target_agency_id: Uuid) -> Access {
        if !user.is_active {
            return Access::deny("Akun pengguna tidak aktif.");
        }
        if user.role == UserRole::SuperAdmin || user.agency_id.is_none() {
            return Access::deny("Akses lokasi hanya untuk pengguna OPD terkait.");
        }
        if user.agency_id == Some(target_agency_id) {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }

    fn check_manage(user: &User, target_agency_id: Uuid) -> Access {
        if !user.is_active {
            return Access::deny("Akun pengguna tidak aktif.");
        }
        if user.role == UserRole::SuperAdmin || user.agency_id.is_none() {
            return Access::deny("Hanya Admin OPD terkait yang dapat mengelola lokasi.");
        }
        if user.agency_id != Some(target_agency_id) {
            return Access::deny_as_not_found();
        }
        if user.role == UserRole::AgencyAdmin {
            Access::allow()
        } else {
            Access::deny("Hanya Admin OPD yang berhak mengelola lokasi lobi.")
        }
    }
}

#[factory(Location)]
pub struct LocationFactory;

impl LocationFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Location> {
        create!(Location {
            agency: Agency::factory(),
            name: format!("Lobi {}", fake.unique().alphanumeric(5).to_uppercase()),
            address: Some(fake.street_address()),
            kiosk_pin_hash: None::<String>,
        })
    }

    pub fn for_agency(self, agency: &Agency) -> Self {
        let agency_id = agency.id;
        self.state(move |loc, _| loc.agency_id(agency_id))
    }

    pub fn with_kiosk_pin_hash(self, hash: impl Into<String>) -> Self {
        let hash = hash.into();
        self.state(move |loc, _| loc.kiosk_pin_hash(Some(hash.clone())))
    }

    pub fn inactive(self) -> Self {
        self.state(|loc, _| loc.is_active(false))
    }
}
