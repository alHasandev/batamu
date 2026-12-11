use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::prelude::Enum;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::models::{Agency, User, UserRole};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum NotificationChannel {
    Email,
    InApp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum NotificationStatus {
    Pending,
    Sent,
    Failed,
}

#[model]
pub struct Notification {
    pub id: Uuid,
    pub agency_id: Uuid,
    pub user_id: Option<Uuid>,
    pub channel: NotificationChannel,
    pub recipient: String,
    pub template: String,
    #[default]
    pub payload_json: serde_json::Value,
    pub status: NotificationStatus,
    pub read_at: Option<Timestamp>,
    pub sent_at: Option<Timestamp>,
    pub last_error: Option<String>,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to]
    pub agency: BelongsTo<Agency>,
    #[belongs_to]
    pub user: BelongsTo<Option<User>>,
}

pub struct NotificationPolicy;

#[policy]
impl NotificationPolicy {
    pub fn view_any(user: &User) -> bool {
        user.is_active && user.role != UserRole::SuperAdmin && user.agency_id.is_some()
    }

    pub fn mark_read(user: &User, notification: &Notification) -> Access {
        if !user.is_active {
            return Access::deny("Akun pengguna tidak aktif.");
        }
        if user.role == UserRole::SuperAdmin || user.agency_id.is_none() {
            return Access::deny("Notifikasi OPD hanya dapat diakses pengguna OPD terkait.");
        }
        if user.agency_id != Some(notification.agency_id) {
            return Access::deny_as_not_found();
        }
        if notification.user_id == Some(user.id) {
            Access::allow()
        } else {
            Access::deny("Anda hanya dapat menandai notifikasi milik Anda sendiri.")
        }
    }
}

#[factory(Notification)]
pub struct NotificationFactory;

impl NotificationFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Notification> {
        create!(Notification {
            agency: Agency::factory(),
            user_id: None::<Uuid>,
            channel: NotificationChannel::InApp,
            recipient: fake.email(),
            template: "visit.submitted".to_owned(),
            payload_json: json!({}),
            status: NotificationStatus::Pending,
            read_at: None::<Timestamp>,
            sent_at: None::<Timestamp>,
            last_error: None::<String>,
        })
    }

    pub fn for_user(self, agency_id: Uuid, user: &User) -> Self {
        let user_id = user.id;
        let email = user.email.clone();
        self.state(move |notif, _| {
            notif
                .agency_id(agency_id)
                .user_id(Some(user_id))
                .recipient(email.clone())
        })
    }
}
