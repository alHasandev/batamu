use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde_json::json;

use crate::models::{Agency, User, UserRole};

#[model]
pub struct AuditLog {
    pub id: Uuid,
    pub agency_id: Option<Uuid>,
    pub actor_user_id: Option<Uuid>,
    pub action: String,
    pub target_type: String,
    pub target_id: Option<Uuid>,
    #[default]
    pub metadata_json: serde_json::Value,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to]
    pub agency: BelongsTo<Option<Agency>>,
    #[belongs_to(foreign_key = "actor_user_id")]
    pub actor: BelongsTo<Option<User>>,
}

pub struct AuditLogPolicy;

#[policy]
impl AuditLogPolicy {
    pub fn view_parent(user: &User) -> bool {
        user.is_active
            && (user.role == UserRole::SuperAdmin || (user.role == UserRole::Executive && user.agency_id.is_none()))
    }

    pub fn view_agency_collection(user: &User) -> bool {
        user.is_active && user.agency_id.is_some() && matches!(user.role, UserRole::AgencyAdmin | UserRole::Executive)
    }

    pub fn view_agency(user: &User, log: &AuditLog) -> Access {
        if !user.is_active {
            return Access::deny("Akun pengguna tidak aktif.");
        }
        if Self::view_parent(user) {
            return Access::allow();
        }
        let Some(user_agency_id) = user.agency_id else {
            return Access::deny("Akses audit log OPD ditolak.");
        };
        if log.agency_id != Some(user_agency_id) {
            return Access::deny_as_not_found();
        }
        if matches!(user.role, UserRole::AgencyAdmin | UserRole::Executive) {
            Access::allow()
        } else {
            Access::deny("Hanya Admin OPD atau Pimpinan OPD yang dapat melihat audit log OPD.")
        }
    }
}

#[factory(AuditLog)]
pub struct AuditLogFactory;

impl AuditLogFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<AuditLog> {
        create!(AuditLog {
            agency_id: None::<Uuid>,
            actor_user_id: None::<Uuid>,
            action: "system.test".to_owned(),
            target_type: "system".to_owned(),
            target_id: None::<Uuid>,
            metadata_json: json!({}),
            ip_address: Some("127.0.0.1".to_owned()),
            user_agent: Some("test-suite".to_owned()),
        })
    }
}
