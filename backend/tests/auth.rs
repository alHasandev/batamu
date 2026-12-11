use app::models::{Agency, AuditLog, User};
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn csrf_login_me_and_logout_manage_httponly_sessions(app: Application) -> laravel::Result<()> {
    let agency = Agency::factory().create().await?;
    let user = create!(User::factory().agency_admin(&agency) {
        email: "admin.auth@opd.go.id",
        password_hash: "SecretPass123!",
    })
    .await?;

    let csrf_res = app.get("/api/v1/auth/csrf").await;
    csrf_res.assert_ok().assert_cookie_present("XSRF-TOKEN");

    let login_res = app
        .post("/api/v1/auth/login")
        .json(json!({
            "email": "ADMIN.AUTH@OPD.GO.ID",
            "password": "SecretPass123!",
        }))
        .await;

    login_res
        .assert_ok()
        .assert_json_path("user.email", "admin.auth@opd.go.id")
        .assert_json_path("user.role", "agency_admin")
        .assert_json_missing_path("user.password_hash")
        .assert_json_missing_path("user.remember_token");

    let has_httponly_session = login_res
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|val| val.to_str().ok())
        .any(|cookie| !cookie.starts_with("XSRF-TOKEN=") && cookie.contains("HttpOnly"));
    assert!(
        has_httponly_session,
        "login response must set an HttpOnly session cookie"
    );

    app.get("/api/v1/auth/me")
        .with_cookies_from(&login_res)
        .await
        .assert_ok()
        .assert_json_path("user.id", user.id.to_string())
        .assert_json_path("user.agency.id", agency.id.to_string());

    let login_log = AuditLog::query()
        .filter(AuditLog::action.eq("auth.login") & AuditLog::actor_user_id.eq(user.id))
        .first()
        .await?;
    assert!(login_log.is_some());

    let logout_res = app.post("/api/v1/auth/logout").with_cookies_from(&login_res).await;
    logout_res.assert_ok();

    app.get("/api/v1/auth/me")
        .with_cookies_from(&logout_res)
        .await
        .assert_unauthorized();

    Ok(())
}

#[laravel::test]
async fn cross_site_request_without_csrf_token_is_rejected(app: Application) -> laravel::Result<()> {
    let agency = Agency::factory().create().await?;
    let _user = create!(User::factory().agency_admin(&agency) {
        email: "csrf@opd.go.id",
        password_hash: "SecretPass123!",
    })
    .await?;

    let response = app
        .post("/api/v1/auth/login")
        .header("sec-fetch-site", "cross-site")
        .json(json!({
            "email": "csrf@opd.go.id",
            "password": "SecretPass123!",
        }))
        .await;

    assert!(
        matches!(response.status().as_u16(), 403 | 419),
        "cross-site POST without CSRF token must be blocked, got {}",
        response.status()
    );

    Ok(())
}

#[laravel::test]
async fn login_rate_limit_blocks_after_five_failures(app: Application) -> laravel::Result<()> {
    let agency = Agency::factory().create().await?;
    let _user = create!(User::factory().agency_admin(&agency) {
        email: "brute@opd.go.id",
        password_hash: "CorrectPass123!",
    })
    .await?;

    for _ in 0..5 {
        app.post("/api/v1/auth/login")
            .json(json!({
                "email": "brute@opd.go.id",
                "password": "WrongPassword!",
            }))
            .await
            .assert_unprocessable();
    }

    app.post("/api/v1/auth/login")
        .json(json!({
            "email": "brute@opd.go.id",
            "password": "CorrectPass123!",
        }))
        .await
        .assert_too_many_requests();

    Ok(())
}

#[laravel::test]
async fn inactive_user_cannot_login_or_access_me(app: Application) -> laravel::Result<()> {
    let agency = Agency::factory().create().await?;
    let user = create!(User::factory().agency_admin(&agency).inactive() {
        email: "inactive@opd.go.id",
        password_hash: "SecretPass123!",
    })
    .await?;

    app.post("/api/v1/auth/login")
        .json(json!({
            "email": "inactive@opd.go.id",
            "password": "SecretPass123!",
        }))
        .await
        .assert_forbidden();

    app.get("/api/v1/auth/me").acting_as(&user).await.assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn authenticated_user_can_change_password(app: Application) -> laravel::Result<()> {
    let agency = Agency::factory().create().await?;
    let user = create!(User::factory().agency_admin(&agency) {
        email: "rotate@opd.go.id",
        password_hash: "OldSecret123!",
    })
    .await?;

    app.post("/api/v1/auth/change-password")
        .acting_as(&user)
        .json(json!({
            "current_password": "WrongPassword!",
            "password": "NewSecret123!",
            "password_confirmation": "NewSecret123!",
        }))
        .await
        .assert_invalid(&["current_password"]);

    app.post("/api/v1/auth/change-password")
        .acting_as(&user)
        .json(json!({
            "current_password": "OldSecret123!",
            "password": "NewSecret123!",
            "password_confirmation": "NewSecret123!",
        }))
        .await
        .assert_ok();

    app.post("/api/v1/auth/login")
        .json(json!({
            "email": "rotate@opd.go.id",
            "password": "NewSecret123!",
        }))
        .await
        .assert_ok();

    let audit = AuditLog::query()
        .filter(AuditLog::action.eq("auth.password_changed") & AuditLog::actor_user_id.eq(user.id))
        .first()
        .await?;
    assert!(audit.is_some());

    Ok(())
}
