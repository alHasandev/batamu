use laravel::model::update;
use laravel::prelude::*;
use laravel::str::Uuid;
use serde::Serialize;

use crate::http::handlers::notifications::{NotificationView, count_unread_in_app};
use crate::http::middleware::agency_scope::ScopedAgency;
use crate::models::{Notification, NotificationPolicy, User};

#[derive(Serialize)]
pub struct NotificationReadResponse {
    pub data: NotificationView,
    pub unread_count: u64,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params(notification_id): Params<Uuid>,
    request: Request,
) -> laravel::Result<Json<NotificationReadResponse>> {
    let scoped = request.extension::<ScopedAgency>().or_abort(403)?;
    let mut notification = Notification::find(notification_id).await?.or_abort(404)?;

    user.authorize(NotificationPolicy::mark_read, &notification).await?;
    laravel::abort_if(notification.agency_id != scoped.0, 404)?;

    if notification.read_at.is_none() {
        update!(notification {
            read_at: Some(laravel::now().timestamp()),
        })
        .await?;
    }

    let unread_count = count_unread_in_app(scoped.0, user.id).await?;

    Ok(Json(NotificationReadResponse {
        data: NotificationView::from(notification),
        unread_count,
    }))
}
