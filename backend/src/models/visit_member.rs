use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::models::{Agency, User, UserRole, Visit};

#[model]
pub struct VisitMember {
    pub id: Uuid,
    pub visit_id: Uuid,
    pub agency_id: Uuid,
    pub full_name: String,
    pub title_or_role: Option<String>,
    #[default]
    pub checked_in: bool,
    pub anonymized_at: Option<Timestamp>,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to]
    pub visit: BelongsTo<Visit>,
    #[belongs_to]
    pub agency: BelongsTo<Agency>,
}

pub struct VisitMemberPolicy;

#[policy]
impl VisitMemberPolicy {
    pub fn view(user: &User, member: &VisitMember) -> Access {
        if !user.is_active {
            return Access::deny("Akun pengguna tidak aktif.");
        }
        if matches!(user.role, UserRole::SuperAdmin | UserRole::Executive) {
            return Access::deny("Peran ini tidak dapat mengakses daftar individu anggota rombongan.");
        }
        if user.agency_id != Some(member.agency_id) {
            return Access::deny_as_not_found();
        }
        Access::allow()
    }
}

#[factory(VisitMember)]
pub struct VisitMemberFactory;

impl VisitMemberFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<VisitMember> {
        create!(VisitMember {
            visit: Visit::factory(),
            agency: Agency::factory(),
            full_name: fake.name(),
            title_or_role: Some("Anggota Delegasi".to_owned()),
            anonymized_at: None::<Timestamp>,
        })
    }

    pub fn for_visit(self, visit: &Visit) -> Self {
        let visit_id = visit.id;
        let agency_id = visit.agency_id;
        self.state(move |member, _| member.visit_id(visit_id).agency_id(agency_id))
    }
}
