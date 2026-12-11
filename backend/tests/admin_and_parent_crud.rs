use app::models::{Agency, AuditLog, Department, Location, User, Visit};
use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;

#[laravel::test]
async fn agency_departments_locations_hosts_and_kiosk_pin_crud_respect_rbac_and_scope(
    app: Application,
) -> laravel::Result<()> {
    let agency_a = Agency::factory().create().await?;
    let agency_b = Agency::factory().create().await?;

    let admin_a = User::factory().agency_admin(&agency_a).create().await?;
    let host_a = User::factory().approver_host(&agency_a).create().await?;
    let recep_a = User::factory().receptionist(&agency_a).create().await?;
    let admin_b = User::factory().agency_admin(&agency_b).create().await?;

    // Department CRUD (+ hierarchy & cross-OPD 404).
    for non_admin in [&host_a, &recep_a] {
        app.post("/api/v1/agency/departments")
            .acting_as(non_admin)
            .json(json!({ "name": "Bidang Uji", "code": "UJI" }))
            .await
            .assert_forbidden();
    }

    let parent_dept_res = app
        .post("/api/v1/agency/departments")
        .acting_as(&admin_a)
        .json(json!({ "name": "Sekretariat", "code": "sekret", "is_active": true }))
        .await;
    parent_dept_res
        .assert_created()
        .assert_json_path("data.code", "SEKRET")
        .assert_json_path("data.name", "Sekretariat");
    let parent_dept_json: serde_json::Value = parent_dept_res.json();
    let parent_dept_id = parent_dept_json["data"]["id"]
        .as_str()
        .expect("department id")
        .to_owned();

    let child_dept_res = app
        .post("/api/v1/agency/departments")
        .acting_as(&admin_a)
        .json(json!({
            "name": "Subbag Umum",
            "code": "UMUM",
            "parent_id": parent_dept_id,
        }))
        .await;
    child_dept_res
        .assert_created()
        .assert_json_path("data.parent_id", &parent_dept_id);
    let child_dept_json: serde_json::Value = child_dept_res.json();
    let child_dept_id = child_dept_json["data"]["id"]
        .as_str()
        .expect("child dept id")
        .to_owned();

    // Update department + verify cross-OPD isolation.
    app.put(format!("/api/v1/agency/departments/{child_dept_id}"))
        .acting_as(&admin_b)
        .json(json!({ "name": "Bajakan" }))
        .await
        .assert_not_found();

    app.put(format!("/api/v1/agency/departments/{child_dept_id}"))
        .acting_as(&admin_a)
        .json(json!({ "name": "Subbag Umum & Kepegawaian", "is_active": false }))
        .await
        .assert_ok()
        .assert_json_path("data.name", "Subbag Umum & Kepegawaian")
        .assert_json_path("data.is_active", false);

    app.get("/api/v1/agency/departments")
        .acting_as(&host_a)
        .await
        .assert_ok()
        .assert_json_count_at("data", 2);

    app.delete(format!("/api/v1/agency/departments/{child_dept_id}"))
        .acting_as(&admin_a)
        .await
        .assert_ok();

    // Location CRUD + Kiosk PIN hashing (never exposes hash) + unlock/session/lock flow.
    let loc_res = app
        .post("/api/v1/agency/locations")
        .acting_as(&admin_a)
        .json(json!({
            "name": "Lobi Gedung A",
            "address": "Jl. Merdeka No. 10",
            "kiosk_pin": "246810",
            "is_active": true,
        }))
        .await;
    loc_res
        .assert_created()
        .assert_json_path("data.name", "Lobi Gedung A")
        .assert_json_path("data.has_kiosk_pin", true)
        .assert_json_missing_path("data.kiosk_pin_hash");
    let loc_json: serde_json::Value = loc_res.json();
    let loc_id = loc_json["data"]["id"].as_str().expect("location id").to_owned();

    // Rotate Kiosk PIN via PUT.
    app.put(format!("/api/v1/agency/locations/{loc_id}"))
        .acting_as(&admin_a)
        .json(json!({ "kiosk_pin": "987654" }))
        .await
        .assert_ok()
        .assert_json_path("data.has_kiosk_pin", true)
        .assert_json_missing_path("data.kiosk_pin_hash");

    // Unlock kiosk with rotated PIN, check GET /kiosk/session & POST /kiosk/lock.
    let unlock_res = app
        .post("/api/v1/kiosk/unlock")
        .json(json!({ "location_id": loc_id, "pin": "987654" }))
        .await;
    unlock_res
        .assert_ok()
        .assert_json_path("location.id", &loc_id)
        .assert_json_path("agency.id", agency_a.id.to_string());

    app.get("/api/v1/kiosk/session")
        .with_cookies_from(&unlock_res)
        .await
        .assert_ok()
        .assert_json_path("location.id", &loc_id);

    let lock_res = app.post("/api/v1/kiosk/lock").with_cookies_from(&unlock_res).await;
    lock_res.assert_ok();

    app.get("/api/v1/kiosk/session")
        .with_cookies_from(&lock_res)
        .await
        .assert_unauthorized();

    // Hosts endpoint returns approver_host & agency_admin in scoped agency only.
    let _host_b = User::factory().approver_host(&agency_b).create().await?;
    let hosts_res = app.get("/api/v1/agency/hosts").acting_as(&host_a).await;
    hosts_res.assert_ok().assert_json_count_at("data", 2);
    let hosts_body = hosts_res.text();
    assert!(hosts_body.contains(&host_a.id.to_string()));
    assert!(hosts_body.contains(&admin_a.id.to_string()));
    assert!(!hosts_body.contains(&recep_a.id.to_string()));

    // Location delete succeeds while unused.
    app.delete(format!("/api/v1/agency/locations/{loc_id}"))
        .acting_as(&admin_a)
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn agency_users_and_settings_crud_with_logo_upload_work_end_to_end(app: Application) -> laravel::Result<()> {
    let s3 = storage::fake("s3")?;

    let agency_a = create!(Agency::factory() {
        slug: "kominfo-crud-test",
    })
    .await?;
    let dept_a = Department::factory().for_agency(&agency_a).create().await?;
    let admin_a = User::factory().agency_admin(&agency_a).create().await?;
    let host_a = User::factory().approver_host(&agency_a).create().await?;

    // Non-admin cannot access /api/v1/agency/users.
    app.get("/api/v1/agency/users")
        .acting_as(&host_a)
        .await
        .assert_forbidden();

    // Disallow setting super_admin role from agency endpoint.
    app.post("/api/v1/agency/users")
        .acting_as(&admin_a)
        .json(json!({
            "role": "super_admin",
            "email": "ilegal@opd.go.id",
            "full_name": "Pengguna Ilegal",
            "password": "PasswordKuat123!",
        }))
        .await
        .assert_invalid(&["role"]);

    // Create valid receptionist user inside OPD A.
    let create_user_res = app
        .post("/api/v1/agency/users")
        .acting_as(&admin_a)
        .json(json!({
            "department_id": dept_a.id,
            "role": "receptionist",
            "nip": "199203032020012001",
            "email": "resepsionis.baru@opd.go.id",
            "full_name": "Siti Resepsionis",
            "job_title": "Petugas Lobi Utama",
            "password": "PasswordKuat123!",
        }))
        .await;
    create_user_res
        .assert_created()
        .assert_json_path("data.email", "resepsionis.baru@opd.go.id")
        .assert_json_path("data.role", "receptionist")
        .assert_json_missing_path("data.password_hash");
    let create_user_json: serde_json::Value = create_user_res.json();
    let created_user_id = create_user_json["data"]["id"].as_str().expect("user id").to_owned();

    // Newly created user can authenticate via POST /api/v1/auth/login.
    app.post("/api/v1/auth/login")
        .json(json!({
            "email": "resepsionis.baru@opd.go.id",
            "password": "PasswordKuat123!",
        }))
        .await
        .assert_ok()
        .assert_json_path("user.id", &created_user_id);

    // Self-deactivation or self-deletion by current agency_admin is blocked.
    app.put(format!("/api/v1/agency/users/{}", admin_a.id))
        .acting_as(&admin_a)
        .json(json!({ "is_active": false }))
        .await
        .assert_invalid(&["is_active"]);

    app.delete(format!("/api/v1/agency/users/{}", admin_a.id))
        .acting_as(&admin_a)
        .await
        .assert_invalid(&["user"]);

    app.delete(format!("/api/v1/agency/users/{created_user_id}"))
        .acting_as(&admin_a)
        .await
        .assert_ok();

    // Agency Settings GET / PUT / Logo Upload + Public Logo endpoint.
    app.get("/api/v1/agency/settings")
        .acting_as(&admin_a)
        .await
        .assert_ok()
        .assert_json_path("data.slug", "kominfo-crud-test");

    app.put("/api/v1/agency/settings")
        .acting_as(&admin_a)
        .json(json!({
            "name": "Dinas Kominfo Uji",
            "short_name": "KOMINFO",
            "require_letter_for_group": false,
            "use_visitor_badge": true,
            "pii_retention_days": 180,
            "letterhead_json": {
                "header_line_1": "PEMERINTAH KOTA UJI",
                "header_line_2": "DINAS KOMUNIKASI DAN INFORMATIKA",
                "address": "Jl. Balai Kota No. 1",
            },
            "operating_hours_json": {
                "timezone": "Asia/Jakarta",
                "days": {
                    "mon": { "open": "07:30", "close": "16:00" }
                }
            }
        }))
        .await
        .assert_ok()
        .assert_json_path("data.short_name", "KOMINFO")
        .assert_json_path("data.pii_retention_days", 180)
        .assert_json_path("data.require_letter_for_group", false);

    let logo_res = app
        .post("/api/v1/agency/settings/logo")
        .acting_as(&admin_a)
        .attach("logo", Attachment::fake_image("logo-opd.png", 128, 128))
        .await;
    let expected_key = format!("agencies/{}/branding/logo.png", agency_a.id);
    logo_res
        .assert_ok()
        .assert_json_path("data.logo_object_key", &expected_key);
    s3.assert_exists(&expected_key).await;

    let public_logo = app.get("/api/v1/public/agencies/kominfo-crud-test/logo").await;
    public_logo.assert_ok();

    Ok(())
}

#[laravel::test]
async fn unmask_pii_requires_reason_and_parent_portal_manages_agencies_and_audit_logs(
    app: Application,
) -> laravel::Result<()> {
    let agency = Agency::factory().create().await?;
    let dept = Department::factory().for_agency(&agency).create().await?;
    let loc = Location::factory().for_agency(&agency).create().await?;
    let admin = User::factory().agency_admin(&agency).create().await?;
    let host = User::factory().approver_host(&agency).create().await?;

    let visit = Visit::factory()
        .for_agency_department(&agency, &dept)
        .with_pii("081233334444", "3273010101880005")
        .create()
        .await?;

    // Admin unmask-pii without reason must fail validation (422).
    app.post(format!("/api/v1/agency/visits/{}/unmask-pii", visit.id))
        .acting_as(&admin)
        .json(json!({ "reason": "   " }))
        .await
        .assert_invalid(&["reason"]);

    // Submit public visit, approve it, and verify printable HTML pass endpoint + filters.
    let submit_res = app
        .post(format!("/api/v1/public/agencies/{}/visits", agency.slug))
        .json(json!({
            "department_id": dept.id,
            "location_id": loc.id,
            "host_user_id": host.id,
            "party_type": "individual",
            "visitor_name": "Budi Tamu Publik",
            "visitor_origin": "Universitas Negeri",
            "visitor_phone": "081355556666",
            "visitor_email": "budi@example.test",
            "id_doc_type": "ktp",
            "id_doc_number": "3273010101910002",
            "purpose_category": "Koordinasi",
            "purpose_detail": "Konsultasi sistem SPBE",
            "scheduled_start_at": "2026-12-14T09:00:00+07:00",
            "scheduled_end_at": "2026-12-14T10:30:00+07:00",
            "privacy_consent_accepted": true,
        }))
        .await;
    submit_res.assert_created();
    let submitted_json: serde_json::Value = submit_res.json();
    let visit_id = submitted_json["visit"]["id"].as_str().expect("visit id");
    let visit_code = submitted_json["visit_code"].as_str().expect("visit code");
    let tracking_token = submitted_json["tracking_token"].as_str().expect("tracking token");

    app.post(format!("/api/v1/agency/visits/{visit_id}/approve"))
        .acting_as(&host)
        .json(json!({ "location_id": loc.id }))
        .await
        .assert_ok();

    let pass_res = app
        .get(format!(
            "/api/v1/public/visits/{visit_code}/pass?token={tracking_token}"
        ))
        .await;
    pass_res.assert_ok();
    let html = pass_res.text();
    assert!(html.contains(visit_code));
    assert!(html.contains("<svg"));

    // Filtered agency visits by date + location_id + limit.
    app.get(format!(
        "/api/v1/agency/visits?location_id={}&date=2026-12-14&limit=10",
        loc.id
    ))
    .acting_as(&host)
    .await
    .assert_ok()
    .assert_json_count_at("data", 1)
    .assert_json_path("data.0.visit_code", visit_code);

    // Parent Portal OPD CRUD + initial agency_admin creation + Audit Log filter.
    let super_admin = User::factory().super_admin().create().await?;
    let parent_exec = User::factory().parent_executive().create().await?;

    // Executive cannot create or mutate OPD; agency_admin cannot access /parent/agencies.
    app.get("/api/v1/parent/agencies")
        .acting_as(&admin)
        .await
        .assert_forbidden();

    app.post("/api/v1/parent/agencies")
        .acting_as(&parent_exec)
        .json(json!({ "slug": "opd-dilarang", "name": "Dilarang", "short_name": "NO" }))
        .await
        .assert_forbidden();

    let created_agency_res = app
        .post("/api/v1/parent/agencies")
        .acting_as(&super_admin)
        .json(json!({
            "slug": "bapenda-baru",
            "name": "Badan Pendapatan Daerah",
            "short_name": "BAPENDA",
            "pii_retention_days": 90,
        }))
        .await;
    created_agency_res
        .assert_created()
        .assert_json_path("data.slug", "bapenda-baru")
        .assert_json_path("data.pii_retention_days", 90);
    let created_agency_json: serde_json::Value = created_agency_res.json();
    let new_agency_id = created_agency_json["data"]["id"]
        .as_str()
        .expect("new agency id")
        .to_owned();

    // Create initial admin user for newly created OPD.
    app.post(format!("/api/v1/parent/agencies/{new_agency_id}/admin-user"))
        .acting_as(&super_admin)
        .json(json!({
            "full_name": "Admin Bapenda Pertama",
            "email": "admin.bapenda@opd.go.id",
            "nip": "198501012010011002",
            "job_title": "Kepala Subbagian Umum",
            "password": "BapendaPassword123!",
        }))
        .await
        .assert_created()
        .assert_json_path("data.email", "admin.bapenda@opd.go.id");

    let bapenda_login = app
        .post("/api/v1/auth/login")
        .json(json!({
            "email": "admin.bapenda@opd.go.id",
            "password": "BapendaPassword123!",
        }))
        .await;
    bapenda_login.assert_ok();

    app.get("/api/v1/agency/settings")
        .with_cookies_from(&bapenda_login)
        .await
        .assert_ok()
        .assert_json_path("data.slug", "bapenda-baru");

    app.get(format!("/api/v1/parent/agencies/{new_agency_id}"))
        .acting_as(&parent_exec)
        .await
        .assert_ok()
        .assert_json_count_at("admins", 1);

    app.put(format!("/api/v1/parent/agencies/{new_agency_id}"))
        .acting_as(&super_admin)
        .json(json!({ "short_name": "BAPENDA-OK", "is_active": true }))
        .await
        .assert_ok()
        .assert_json_path("data.short_name", "BAPENDA-OK");

    // Audit log filtering + confirm zero raw visitor PII leakage.
    let audit_res = app
        .get(format!(
            "/api/v1/parent/audit-logs?agency_id={new_agency_id}&action=agency.admin_user_created"
        ))
        .acting_as(&parent_exec)
        .await;
    audit_res
        .assert_ok()
        .assert_json_count_at("data", 1)
        .assert_json_path("data.0.agency_short_name", "BAPENDA-OK");

    let audit_body = audit_res.text();
    assert!(!audit_body.contains("081233334444"));
    assert!(!audit_body.contains("3273010101880005"));
    assert!(!audit_body.contains("3273010101910002"));

    let _ = AuditLog::query().count().await?;
    Ok(())
}
