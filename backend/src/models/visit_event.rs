use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde_json::json;

use crate::models::{Agency, User, UserRole, Visit};

#[model]
pub struct VisitEvent {
    pub id: Uuid,
    pub visit_id: Uuid,
    pub agency_id: Uuid,
    pub event_type: String,
    pub actor_user_id: Option<Uuid>,
    pub note: Option<String>,
    #[default]
    pub metadata_json: serde_json::Value,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to]
    pub visit: BelongsTo<Visit>,
    #[belongs_to]
    pub agency: BelongsTo<Agency>,
    #[belongs_to(foreign_key = "actor_user_id")]
    pub actor: BelongsTo<Option<User>>,
}

pub struct VisitEventPolicy;

#[policy]
impl VisitEventPolicy {
    pub fn view(user: &User, event: &VisitEvent) -> Access {
        if !user.is_active {
            return Access::deny("Akun pengguna tidak aktif.");
        }
        if matches!(user.role, UserRole::SuperAdmin | UserRole::Executive) {
            return Access::deny("Peran ini tidak dapat mengakses riwayat kunjungan detail OPD.");
        }
        if user.agency_id != Some(event.agency_id) {
            return Access::deny_as_not_found();
        }
        Access::allow()
    }
}

#[factory(VisitEvent)]
pub struct VisitEventFactory;

impl VisitEventFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<VisitEvent> {
        create!(VisitEvent {
            visit: Visit::factory(),
            agency: Agency::factory(),
            event_type: "visit.submitted".to_owned(),
            actor_user_id: None::<Uuid>,
            note: None::<String>,
            metadata_json: json!({}),
        })
    }

    pub fn for_visit(self, visit: &Visit) -> Self {
        let visit_id = visit.id;
        let agency_id = visit.agency_id;
        self.state(move |event, _| event.visit_id(visit_id).agency_id(agency_id))
    }
}
