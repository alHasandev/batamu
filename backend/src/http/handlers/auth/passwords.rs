use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::json;

use crate::actions::audit::{AuditEntry, record_audit_log};
use crate::http::handlers::auth::sessions::MessageResponse;
use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct ChangePasswordInput {
    #[validate(required, current_password)]
    pub current_password: Password,
    #[validate(required, password, confirmed)]
    pub password: Password,
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    auth: Auth<User>,
    input: ValidRequest<ChangePasswordInput>,
) -> laravel::Result<Json<MessageResponse>> {
    auth.update_password(&input.password).await?;

    record_audit_log(AuditEntry::from_request(
        Some(input.request()),
        user.agency_id,
        Some(user.id),
        "auth.password_changed",
        "user",
        Some(user.id),
        json!({}),
    ))
    .await?;

    Ok(Json(MessageResponse {
        message: "Kata sandi berhasil diperbarui.".to_owned(),
    }))
}
