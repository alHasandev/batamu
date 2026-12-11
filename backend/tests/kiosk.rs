use app::models::{Agency, AuditLog, Department, Location, Notification, User, Visit, VisitStatus};
use laravel::hash;
use laravel::http::client::Attachment;
use laravel::storage;
use laravel::testing::prelude::*;

#[laravel::test]
async fn kiosk_requires_unlock_enforces_pin_rate_limit_and_logs_audit(app: Application) -> laravel::Result<()> {
    let agency = Agency::factory().create().await?;
    let dept = Department::factory().for_agency(&agency).create().await?;
    let pin_hash = hash::make("654321").await?;
    let loc_rate = Location::factory()
        .for_agency(&agency)
        .with_kiosk_pin_hash(pin_hash.as_str())
        .create()
        .await?;
    let loc_valid = Location::factory()
        .for_agency(&agency)
        .with_kiosk_pin_hash(pin_hash.as_str())
        .create()
        .await?;
    let host = User::factory().approver_host(&agency).create().await?;

    // Unauthenticated Kiosk operational endpoints return 401.
    app.post("/api/v1/kiosk/walk-in")
        .json(json!({
            "department_id": dept.id,
            "party_type": "individual",
            "visitor_name": "Tamu",
            "purpose_category": "Informasi",
            "privacy_consent_accepted": true
        }))
        .await
        .assert_unauthorized();

    app.post("/api/v1/kiosk/scan")
        .json(json!({ "code": "VST-20261210-000001" }))
        .await
        .assert_unauthorized();

    // Wrong PIN 5 times -> 422, 6th attempt -> 429 Too Many Requests.
    for _ in 0..5 {
        app.post("/api/v1/kiosk/unlock")
            .json(json!({
                "location_id": loc_rate.id,
                "pin": "000000"
            }))
            .await
            .assert_invalid(&["pin"]);
    }

    app.post("/api/v1/kiosk/unlock")
        .json(json!({
            "location_id": loc_rate.id,
            "pin": "654321"
        }))
        .await
        .assert_too_many_requests();

    // Correct PIN on another location -> 200 OK & AuditLog entry.
    let unlock_res = app
        .post("/api/v1/kiosk/unlock")
        .json(json!({
            "location_id": loc_valid.id,
            "pin": "654321"
        }))
        .await;

    unlock_res
        .assert_ok()
        .assert_json_path("agency.id", agency.id.to_string())
        .assert_json_path("location.id", loc_valid.id.to_string())
        .assert_json_missing_path("location.kiosk_pin_hash")
        .assert_json_count_at("departments", 1)
        .assert_json_path("hosts.0.id", host.id.to_string());

    let audit = AuditLog::query()
        .filter(
            AuditLog::action.eq("kiosk.unlocked")
                & AuditLog::agency_id.eq(Some(agency.id))
                & AuditLog::target_id.eq(Some(loc_valid.id)),
        )
        .first()
        .await?;
    assert!(audit.is_some());

    Ok(())
}

#[laravel::test]
async fn kiosk_walk_in_and_qr_scan_enforce_consent_and_agency_isolation(app: Application) -> laravel::Result<()> {
    let s3 = storage::fake("s3")?;

    let agency_a = Agency::factory().create().await?;
    let dept_a = Department::factory().for_agency(&agency_a).create().await?;
    let pin_hash = hash::make("246810").await?;
    let loc_a = Location::factory()
        .for_agency(&agency_a)
        .with_kiosk_pin_hash(pin_hash.as_str())
        .create()
        .await?;
    let host_a = User::factory().approver_host(&agency_a).create().await?;

    let agency_b = Agency::factory().create().await?;
    let dept_b = Department::factory().for_agency(&agency_b).create().await?;

    let unlock_res = app
        .post("/api/v1/kiosk/unlock")
        .json(json!({
            "location_id": loc_a.id,
            "pin": "246810"
        }))
        .await;
    unlock_res.assert_ok();

    // Kiosk walk-in requires privacy consent.
    app.post("/api/v1/kiosk/walk-in")
        .with_cookies_from(&unlock_res)
        .json(json!({
            "department_id": dept_a.id,
            "party_type": "individual",
            "visitor_name": "Tamu Tanpa Consent",
            "purpose_category": "Konsultasi",
            "privacy_consent_accepted": false
        }))
        .await
        .assert_invalid(&["privacy_consent_accepted"]);

    // Kiosk walk-in rejects department from another OPD.
    app.post("/api/v1/kiosk/walk-in")
        .with_cookies_from(&unlock_res)
        .json(json!({
            "department_id": dept_b.id,
            "party_type": "individual",
            "visitor_name": "Tamu Lintas OPD",
            "purpose_category": "Konsultasi",
            "privacy_consent_accepted": true
        }))
        .await
        .assert_invalid(&["department_id"]);

    // Valid Kiosk walk-in with photo upload -> 201 Created, bound to agency_a & loc_a.
    let walk_in_res = app
        .post("/api/v1/kiosk/walk-in")
        .with_cookies_from(&unlock_res)
        .header("accept", "application/json")
        .attach("photo", Attachment::fake_image("kiosk-selfie.png", 160, 160))
        .form([
            ("department_id", dept_a.id.to_string()),
            ("host_user_id", host_a.id.to_string()),
            ("party_type", "individual".to_owned()),
            ("visitor_name", "Rudi Kiosk".to_owned()),
            ("visitor_phone", "081200009999".to_owned()),
            ("purpose_category", "Pertemuan".to_owned()),
            ("privacy_consent_accepted", "true".to_owned()),
        ])
        .await;

    walk_in_res
        .assert_created()
        .assert_json_path("visit.agency_id", agency_a.id.to_string())
        .assert_json_path("visit.location_id", loc_a.id.to_string())
        .assert_json_path("visit.status", "checked_in")
        .assert_json_path("visit.visit_kind", "walk_in")
        .assert_json_path("visit.has_photo", true);

    let walk_in_json: serde_json::Value = walk_in_res.json();
    let walk_in_id = walk_in_json["visit"]["id"].as_str().expect("walk in id");
    s3.assert_exists(&format!("agencies/{}/visits/{}/photo.png", agency_a.id, walk_in_id))
        .await;

    let notif_exists = Notification::query()
        .filter(
            Notification::agency_id.eq(agency_a.id)
                & Notification::user_id.eq(Some(host_a.id))
                & Notification::template.eq("visit.walk_in_arrived"),
        )
        .exists()
        .await?;
    assert!(notif_exists);

    // Kiosk scan check-in and check-out + cross-OPD code rejection (404).
    let visit_a = Visit::factory()
        .for_agency_department(&agency_a, &dept_a)
        .status(VisitStatus::Approved)
        .create()
        .await?;
    let visit_b = Visit::factory()
        .for_agency_department(&agency_b, &dept_b)
        .status(VisitStatus::Approved)
        .create()
        .await?;

    app.post("/api/v1/kiosk/scan")
        .with_cookies_from(&unlock_res)
        .json(json!({ "code": visit_b.visit_code }))
        .await
        .assert_not_found();

    app.post("/api/v1/kiosk/scan")
        .with_cookies_from(&unlock_res)
        .json(json!({
            "code": format!("https://tamu.pemda.go.id/lacak/{}?token=ignored", visit_a.visit_code)
        }))
        .await
        .assert_ok()
        .assert_json_path("action", "checked_in")
        .assert_json_path("visit.status", "checked_in");

    app.post("/api/v1/kiosk/scan")
        .with_cookies_from(&unlock_res)
        .json(json!({ "code": visit_a.visit_code }))
        .await
        .assert_ok()
        .assert_json_path("action", "checked_out")
        .assert_json_path("visit.status", "checked_out");

    app.post("/api/v1/kiosk/scan")
        .with_cookies_from(&unlock_res)
        .json(json!({ "code": visit_a.visit_code }))
        .await
        .assert_status(409);

    Ok(())
}
