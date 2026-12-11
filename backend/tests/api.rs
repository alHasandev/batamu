use laravel::testing::prelude::*;

#[laravel::test]
async fn the_health_endpoint_reports_ok(app: Application) {
    app.get("/api/v1/health").await.assert_ok().assert_json(json!({
        "status": "ok",
        "service": "portal-tamu-digital-api",
        "version": "0.1.0",
    }));
}

#[laravel::test]
async fn the_api_reports_laravels_version(app: Application) {
    app.get("/api/v1/version")
        .await
        .assert_ok()
        .assert_json(json!({ "laravel": laravel::VERSION }));
}
