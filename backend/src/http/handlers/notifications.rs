use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::http::middleware::agency_scope::ScopedAgency;
use crate::models::{Notification, NotificationChannel, NotificationPolicy, NotificationStatus, User};

#[laravel::query]
pub struct NotificationFilters {
    pub unread_only: Option<bool>,
    pub limit: Option<u64>,
}

#[derive(Serialize)]
pub struct NotificationView {
    pub id: Uuid,
    pub agency_id: Uuid,
    pub user_id: Option<Uuid>,
    pub channel: NotificationChannel,
    pub template: String,
    pub payload_json: serde_json::Value,
    pub status: NotificationStatus,
    pub read_at: Option<Timestamp>,
    pub sent_at: Option<Timestamp>,
    pub created_at: Timestamp,
}

impl From<Notification> for NotificationView {
    fn from(notif: Notification) -> Self {
        Self {
            id: notif.id,
            agency_id: notif.agency_id,
            user_id: notif.user_id,
            channel: notif.channel,
            template: notif.template,
            payload_json: notif.payload_json,
            status: notif.status,
            read_at: notif.read_at,
            sent_at: notif.sent_at,
            created_at: notif.created_at,
        }
    }
}

#[derive(Serialize)]
pub struct NotificationListResponse {
    pub data: Vec<NotificationView>,
    pub unread_count: u64,
}

pub async fn count_unread_in_app(agency_id: Uuid, user_id: Uuid) -> laravel::Result<u64> {
    Notification::query()
        .filter(
            Notification::agency_id.eq(agency_id)
                & Notification::user_id.eq(Some(user_id))
                & Notification::channel.eq(NotificationChannel::InApp)
                & Notification::read_at.is_null(),
        )
        .count()
        .await
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(filters): Query<NotificationFilters>,
    request: Request,
) -> laravel::Result<Json<NotificationListResponse>> {
    user.authorize(NotificationPolicy::view_any, ()).await?;

    let scoped = request.extension::<ScopedAgency>().or_abort(403)?;
    let limit = filters.limit.unwrap_or(30).clamp(1, 100);
    let unread_only = filters.unread_only.unwrap_or(false);

    let notifications = Notification::query()
        .filter(
            Notification::agency_id.eq(scoped.0)
                & Notification::user_id.eq(Some(user.id))
                & Notification::channel.eq(NotificationChannel::InApp),
        )
        .when(unread_only, |q| q.filter(Notification::read_at.is_null()))
        .latest(Notification::created_at)
        .order_by(Notification::id.desc())
        .limit(limit)
        .get()
        .await?;

    let unread_count = count_unread_in_app(scoped.0, user.id).await?;
    let data = notifications.into_iter().map(NotificationView::from).collect();

    Ok(Json(NotificationListResponse { data, unread_count }))
}
