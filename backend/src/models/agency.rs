use laravel::auth::{Access, policy};
use laravel::model::{Faker, HasMany, IntoCreate, create, factory, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde_json::json;

use crate::models::{Department, Location, User, UserRole, Visit};

#[model]
pub struct Agency {
    pub id: Uuid,
    pub slug: String,
    pub name: String,
    pub short_name: String,
    pub logo_object_key: Option<String>,
    #[default]
    pub letterhead_json: serde_json::Value,
    #[default]
    pub operating_hours_json: serde_json::Value,
    #[default]
    pub require_letter_for_group: bool,
    #[default]
    pub use_visitor_badge: bool,
    #[default]
    pub pii_retention_days: i32,
    #[default]
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[has_many]
    pub departments: HasMany<Department>,
    #[has_many]
    pub locations: HasMany<Location>,
    #[has_many]
    pub users: HasMany<User>,
    #[has_many]
    pub visits: HasMany<Visit>,
}

pub struct AgencyPolicy;

#[policy]
impl AgencyPolicy {
    pub fn view_any(user: &User) -> bool {
        user.is_active && matches!(user.role, UserRole::SuperAdmin | UserRole::Executive)
    }

    pub fn view(user: &User, agency: &Agency) -> Access {
        if !user.is_active {
            return Access::deny("Akun pengguna tidak aktif.");
        }
        if matches!(user.role, UserRole::SuperAdmin) || (user.role == UserRole::Executive && user.agency_id.is_none()) {
            return Access::allow();
        }
        if user.agency_id == Some(agency.id) {
            return Access::allow();
        }
        Access::deny_as_not_found()
    }

    pub fn create(user: &User) -> bool {
        user.is_active && user.role == UserRole::SuperAdmin
    }

    pub fn update(user: &User, agency: &Agency) -> Access {
        if !user.is_active {
            return Access::deny("Akun pengguna tidak aktif.");
        }
        if user.role == UserRole::SuperAdmin {
            return Access::allow();
        }
        if user.agency_id != Some(agency.id) {
            return if user.agency_id.is_some() {
                Access::deny_as_not_found()
            } else {
                Access::deny("Anda tidak memiliki akses mengubah pengaturan OPD ini.")
            };
        }
        if user.role == UserRole::AgencyAdmin {
            Access::allow()
        } else {
            Access::deny("Hanya Admin OPD atau Super Admin yang dapat mengubah pengaturan OPD.")
        }
    }

    pub fn delete(user: &User, _agency: &Agency) -> bool {
        user.is_active && user.role == UserRole::SuperAdmin
    }

    pub fn view_reports(user: &User, agency: &Agency) -> Access {
        if !user.is_active {
            return Access::deny("Akun pengguna tidak aktif.");
        }
        if user.role == UserRole::SuperAdmin || user.agency_id.is_none() {
            return Access::deny("Laporan OPD hanya dapat diakses oleh pengguna OPD terkait.");
        }
        if user.agency_id != Some(agency.id) {
            return Access::deny_as_not_found();
        }
        if matches!(user.role, UserRole::AgencyAdmin | UserRole::Executive) {
            Access::allow()
        } else {
            Access::deny("Hanya Admin OPD atau Pimpinan OPD yang dapat mengakses laporan kunjungan.")
        }
    }
}

#[factory(Agency)]
pub struct AgencyFactory;

impl AgencyFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Agency> {
        let slug = fake.unique().slug();
        let short_name = format!("OPD-{}", fake.alphanumeric(4).to_uppercase());
        create!(Agency {
            slug,
            name: format!("Dinas {}", fake.company()),
            short_name,
            letterhead_json: json!({
                "header_line_1": "PEMERINTAH DAERAH",
                "header_line_2": "ORGANISASI PERANGKAT DAERAH",
                "address": fake.street_address(),
            }),
            operating_hours_json: json!({
                "timezone": "Asia/Jakarta",
                "days": {
                    "mon": { "open": "08:00", "close": "16:00" },
                    "tue": { "open": "08:00", "close": "16:00" },
                    "wed": { "open": "08:00", "close": "16:00" },
                    "thu": { "open": "08:00", "close": "16:00" },
                    "fri": { "open": "08:00", "close": "16:30" }
                }
            }),
        })
    }

    pub fn inactive(self) -> Self {
        self.state(|agency, _| agency.is_active(false))
    }
}
