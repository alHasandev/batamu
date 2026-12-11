use laravel::auth::{Access, Authenticatable, RememberToken, policy};
use laravel::hash::PasswordHash;
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::prelude::Enum;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Agency, Department};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum UserRole {
    SuperAdmin,
    AgencyAdmin,
    ApproverHost,
    Receptionist,
    Executive,
}

#[model]
#[derive(Authenticatable)]
pub struct User {
    pub id: Uuid,
    pub agency_id: Option<Uuid>,
    pub department_id: Option<Uuid>,
    pub role: UserRole,
    pub nip: Option<String>,
    pub email: String,
    pub full_name: String,
    pub job_title: Option<String>,
    #[auth(password)]
    #[serde(skip)]
    pub password_hash: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    #[default]
    pub sso_provider: Option<String>,
    #[default]
    pub sso_subject: Option<String>,
    #[default]
    pub sso_linked_at: Option<Timestamp>,
    #[default]
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub agency: BelongsTo<Option<Agency>>,
    #[belongs_to]
    pub department: BelongsTo<Option<Department>>,
}

impl User {
    pub fn is_parent_level(&self) -> bool {
        self.agency_id.is_none()
    }

    pub fn belongs_to_agency(&self, agency_id: Uuid) -> bool {
        self.agency_id == Some(agency_id)
    }
}

pub struct UserPolicy;

#[policy]
impl UserPolicy {
    pub fn view_any(user: &User) -> bool {
        user.is_active && matches!(user.role, UserRole::AgencyAdmin | UserRole::SuperAdmin)
    }

    pub fn view(actor: &User, target: &User) -> Access {
        if !actor.is_active {
            return Access::deny("Akun pengguna tidak aktif.");
        }
        if actor.id == target.id {
            return Access::allow();
        }
        if actor.role == UserRole::SuperAdmin {
            return if target.role == UserRole::AgencyAdmin {
                Access::allow()
            } else {
                Access::deny("Super Admin hanya mengelola akun Admin OPD.")
            };
        }
        let Some(actor_agency_id) = actor.agency_id else {
            return Access::deny("Anda tidak memiliki akses mengelola pengguna OPD.");
        };
        if target.agency_id != Some(actor_agency_id) {
            return Access::deny_as_not_found();
        }
        if actor.role == UserRole::AgencyAdmin {
            Access::allow()
        } else {
            Access::deny("Hanya Admin OPD yang dapat melihat daftar pengguna.")
        }
    }

    pub fn create(actor: &User) -> bool {
        actor.is_active && actor.role == UserRole::AgencyAdmin && actor.agency_id.is_some()
    }

    pub fn create_agency_admin(actor: &User) -> bool {
        actor.is_active && actor.role == UserRole::SuperAdmin && actor.agency_id.is_none()
    }

    pub fn update(actor: &User, target: &User) -> Access {
        if !actor.is_active {
            return Access::deny("Akun pengguna tidak aktif.");
        }
        if actor.role == UserRole::SuperAdmin {
            return if target.role == UserRole::AgencyAdmin {
                Access::allow()
            } else {
                Access::deny("Super Admin hanya mengelola akun Admin OPD.")
            };
        }
        let Some(actor_agency_id) = actor.agency_id else {
            return Access::deny("Anda tidak memiliki akses mengelola pengguna OPD.");
        };
        if target.agency_id != Some(actor_agency_id) {
            return Access::deny_as_not_found();
        }
        if actor.role == UserRole::AgencyAdmin {
            Access::allow()
        } else {
            Access::deny("Hanya Admin OPD yang dapat mengubah pengguna.")
        }
    }
}

#[factory(User)]
pub struct UserFactory;

impl UserFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<User> {
        create!(User {
            agency: Agency::factory(),
            department_id: None::<Uuid>,
            role: UserRole::ApproverHost,
            nip: Some(format!("199001012015031{}", fake.number(100..=999))),
            email: fake.unique().email(),
            full_name: fake.name(),
            job_title: Some("Analis Layanan".to_owned()),
            password_hash: "password",
            sso_provider: None::<String>,
            sso_subject: None::<String>,
            sso_linked_at: None::<Timestamp>,
        })
    }

    pub fn super_admin(self) -> Self {
        self.state(|user, _| {
            user.role(UserRole::SuperAdmin)
                .agency_id(None::<Uuid>)
                .department_id(None::<Uuid>)
                .job_title(Some("Super Admin Portal Induk".to_owned()))
        })
    }

    pub fn parent_executive(self) -> Self {
        self.state(|user, _| {
            user.role(UserRole::Executive)
                .agency_id(None::<Uuid>)
                .department_id(None::<Uuid>)
                .job_title(Some("Pimpinan Daerah".to_owned()))
        })
    }

    pub fn agency_admin(self, agency: &Agency) -> Self {
        let agency_id = agency.id;
        self.state(move |user, _| {
            user.role(UserRole::AgencyAdmin)
                .agency_id(Some(agency_id))
                .job_title(Some("Admin OPD".to_owned()))
        })
    }

    pub fn approver_host(self, agency: &Agency) -> Self {
        let agency_id = agency.id;
        self.state(move |user, _| {
            user.role(UserRole::ApproverHost)
                .agency_id(Some(agency_id))
                .job_title(Some("Kepala Bidang".to_owned()))
        })
    }

    pub fn receptionist(self, agency: &Agency) -> Self {
        let agency_id = agency.id;
        self.state(move |user, _| {
            user.role(UserRole::Receptionist)
                .agency_id(Some(agency_id))
                .job_title(Some("Petugas Resepsionis".to_owned()))
        })
    }

    pub fn agency_executive(self, agency: &Agency) -> Self {
        let agency_id = agency.id;
        self.state(move |user, _| {
            user.role(UserRole::Executive)
                .agency_id(Some(agency_id))
                .job_title(Some("Kepala OPD".to_owned()))
        })
    }

    pub fn inactive(self) -> Self {
        self.state(|user, _| user.is_active(false))
    }
}
