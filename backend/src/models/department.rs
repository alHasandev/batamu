use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::models::{Agency, User, UserRole};

#[model]
pub struct Department {
    pub id: Uuid,
    pub agency_id: Uuid,
    pub parent_id: Option<Uuid>,
    pub name: String,
    pub code: String,
    #[default]
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub agency: BelongsTo<Agency>,
    #[belongs_to(foreign_key = "parent_id")]
    pub parent: BelongsTo<Option<Department>>,
}

pub struct DepartmentPolicy;

#[policy]
impl DepartmentPolicy {
    pub fn view_any(user: &User) -> bool {
        user.is_active && user.role != UserRole::SuperAdmin && user.agency_id.is_some()
    }

    pub fn view(user: &User, department: &Department) -> Access {
        Self::check_agency_read(user, department.agency_id)
    }

    pub fn create(user: &User) -> bool {
        user.is_active && user.role == UserRole::AgencyAdmin && user.agency_id.is_some()
    }

    pub fn update(user: &User, department: &Department) -> Access {
        Self::check_agency_manage(user, department.agency_id)
    }

    pub fn delete(user: &User, department: &Department) -> Access {
        Self::check_agency_manage(user, department.agency_id)
    }
}

impl DepartmentPolicy {
    fn check_agency_read(user: &User, target_agency_id: Uuid) -> Access {
        if !user.is_active {
            return Access::deny("Akun pengguna tidak aktif.");
        }
        if user.role == UserRole::SuperAdmin || user.agency_id.is_none() {
            return Access::deny("Akses data bidang hanya untuk pengguna OPD terkait.");
        }
        if user.agency_id == Some(target_agency_id) {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }

    fn check_agency_manage(user: &User, target_agency_id: Uuid) -> Access {
        if !user.is_active {
            return Access::deny("Akun pengguna tidak aktif.");
        }
        if user.role == UserRole::SuperAdmin || user.agency_id.is_none() {
            return Access::deny("Hanya Admin OPD terkait yang dapat mengelola bidang.");
        }
        if user.agency_id != Some(target_agency_id) {
            return Access::deny_as_not_found();
        }
        if user.role == UserRole::AgencyAdmin {
            Access::allow()
        } else {
            Access::deny("Hanya Admin OPD yang berhak mengelola unit/bidang.")
        }
    }
}

#[factory(Department)]
pub struct DepartmentFactory;

impl DepartmentFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Department> {
        create!(Department {
            agency: Agency::factory(),
            parent_id: None::<Uuid>,
            name: format!("Bidang {}", fake.word()),
            code: fake.unique().alphanumeric(6).to_uppercase(),
        })
    }

    pub fn for_agency(self, agency: &Agency) -> Self {
        let agency_id = agency.id;
        self.state(move |dept, _| dept.agency_id(agency_id))
    }

    pub fn inactive(self) -> Self {
        self.state(|dept, _| dept.is_active(false))
    }
}
