use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::{InvalidInput, ValidRequest};
use serde::Serialize;
use serde_json::json;

use crate::actions::audit::{AuditEntry, record_audit_log};
use crate::http::handlers::auth::{AuthUserView, build_auth_user_view};
use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct LoginInput {
    #[transform(lowercase)]
    #[validate(required, email)]
    pub email: String,
    #[validate(required)]
    pub password: Password,
    pub remember: Option<bool>,
}

#[derive(Serialize)]
pub struct SessionResponse {
    pub user: AuthUserView,
}

#[derive(Serialize)]
pub struct MessageResponse {
    pub message: String,
}

pub async fn store(auth: Auth<User>, input: ValidRequest<LoginInput>) -> laravel::Result<Json<SessionResponse>> {
    let limit = Limit::per_minute(5);
    let key = format!("login:{}|{}", input.email, input.request().ip());

    rate_limit::check(&key, limit).await??;

    if let Some(candidate) = User::query().filter(User::email.eq(&input.email)).first().await?
        && !candidate.is_active
    {
        rate_limit::hit(&key, limit).await?;
        if laravel::hash::check(&input.password, &candidate.password_hash).await {
            record_audit_log(AuditEntry::from_request(
                Some(input.request()),
                candidate.agency_id,
                Some(candidate.id),
                "auth.login_blocked_inactive",
                "user",
                Some(candidate.id),
                json!({ "email": input.email }),
            ))
            .await?;
            laravel::abort!(403, "Akun pengguna tidak aktif.");
        }

        return Err(InvalidInput::new()
            .with("email", "Kredensial yang diberikan tidak cocok dengan catatan kami.")
            .into());
    }

    let user = match auth
        .attempt(&input.email, &input.password)
        .remember(input.remember.unwrap_or(false))
        .await
    {
        Ok(user) => user,
        Err(error) => {
            rate_limit::hit(&key, limit).await?;
            return Err(error);
        }
    };

    rate_limit::clear(&key).await?;

    record_audit_log(AuditEntry::from_request(
        Some(input.request()),
        user.agency_id,
        Some(user.id),
        "auth.login",
        "user",
        Some(user.id),
        json!({ "role": user.role }),
    ))
    .await?;

    let view = build_auth_user_view(&user).await?;
    Ok(Json(SessionResponse { user: view }))
}

pub async fn show(Authenticated(user): Authenticated<User>) -> laravel::Result<Json<SessionResponse>> {
    let view = build_auth_user_view(&user).await?;
    Ok(Json(SessionResponse { user: view }))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    auth: Auth<User>,
    request: Request,
) -> laravel::Result<Json<MessageResponse>> {
    record_audit_log(AuditEntry::from_request(
        Some(&request),
        user.agency_id,
        Some(user.id),
        "auth.logout",
        "user",
        Some(user.id),
        json!({}),
    ))
    .await?;

    auth.logout().await?;

    Ok(Json(MessageResponse {
        message: "Sesi berhasil diakhiri.".to_owned(),
    }))
}
