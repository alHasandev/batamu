use app::models::{
    Agency, AuditLog, Department, Location, Notification, User, UserRole, Visit, VisitEvent, VisitMember,
};
use app::seeders::{
    DEMO_BAPPEDA_ADMIN_EMAIL, DEMO_BAPPEDA_APPROVED_CODE, DEMO_BAPPEDA_EXEC_EMAIL, DEMO_BAPPEDA_HOST_EMAIL,
    DEMO_BAPPEDA_LOBBY_PIN, DEMO_BAPPEDA_RECEP_EMAIL, DEMO_DISKOMINFO_ADMIN_EMAIL, DEMO_DISKOMINFO_APPROVED_CODE,
    DEMO_DISKOMINFO_APPROVED_TOKEN, DEMO_DISKOMINFO_HOST_APTIKA_EMAIL, DEMO_DISKOMINFO_LOBBY_PIN,
    DEMO_DISKOMINFO_RECEP_EMAIL, DEMO_DISKOMINFO_RESCHEDULED_CODE, DEMO_DISKOMINFO_RESCHEDULED_TOKEN,
    DEMO_DISKOMINFO_SUBMITTED_CODE, DEMO_PARENT_EXEC_EMAIL, DEMO_STAFF_PASSWORD, DEMO_SUPER_ADMIN_EMAIL, database,
};
use laravel::testing::prelude::*;

async fn table_counts() -> laravel::Result<(u64, u64, u64, u64, u64, u64, u64, u64, u64)> {
    Ok((
        Agency::query().count().await?,
        Department::query().count().await?,
        Location::query().count().await?,
        User::query().count().await?,
        Visit::query().count().await?,
        VisitMember::query().count().await?,
        VisitEvent::query().count().await?,
        Notification::query().count().await?,
        AuditLog::query().count().await?,
    ))
}

#[laravel::test]
async fn demo_seeder_is_idempotent_and_populates_parent_two_opds_five_roles_and_kiosk_pins(
    app: Application,
) -> laravel::Result<()> {
    app.seed(database).await;
    let first_counts = table_counts().await?;
    assert_eq!(first_counts, (2, 7, 3, 11, 10, 7, 10, 2, 5));

    // Running the default seeder a second time must be a complete no-op.
    app.seed(database).await;
    let second_counts = table_counts().await?;
    assert_eq!(second_counts, first_counts);

    let diskominfo = Agency::query()
        .filter(Agency::slug.eq("diskominfo"))
        .first()
        .await?
        .expect("diskominfo agency seeded");
    let bappeda = Agency::query()
        .filter(Agency::slug.eq("bappeda"))
        .first()
        .await?
        .expect("bappeda agency seeded");

    assert_eq!(
        diskominfo.letterhead_json["header_line_2"].as_str(),
        Some("DINAS KOMUNIKASI DAN INFORMATIKA")
    );
    assert_eq!(
        diskominfo.operating_hours_json["timezone"].as_str(),
        Some("Asia/Jakarta")
    );
    assert!(diskominfo.require_letter_for_group);
    assert!(diskominfo.use_visitor_badge);
    assert!(!bappeda.require_letter_for_group);
    assert!(!bappeda.use_visitor_badge);

    // Verify hierarchical department under Sekretariat Dinas in Diskominfo.
    let sekret = Department::query()
        .filter(Department::agency_id.eq(diskominfo.id) & Department::code.eq("SEKRET"))
        .first()
        .await?
        .expect("SEKRET exists");
    let umum = Department::query()
        .filter(Department::agency_id.eq(diskominfo.id) & Department::code.eq("UMUM"))
        .first()
        .await?
        .expect("UMUM exists");
    assert_eq!(umum.parent_id, Some(sekret.id));

    // Verify all 5 RBAC roles exist as active accounts with expected scope.
    let super_admin = User::query()
        .filter(User::email.eq(DEMO_SUPER_ADMIN_EMAIL))
        .first()
        .await?
        .expect("super_admin seeded");
    assert_eq!(super_admin.role, UserRole::SuperAdmin);
    assert!(super_admin.agency_id.is_none());

    let parent_exec = User::query()
        .filter(User::email.eq(DEMO_PARENT_EXEC_EMAIL))
        .first()
        .await?
        .expect("parent executive seeded");
    assert_eq!(parent_exec.role, UserRole::Executive);
    assert!(parent_exec.agency_id.is_none());

    for (email, expected_agency_id, expected_role) in [
        (DEMO_DISKOMINFO_ADMIN_EMAIL, diskominfo.id, UserRole::AgencyAdmin),
        (DEMO_DISKOMINFO_HOST_APTIKA_EMAIL, diskominfo.id, UserRole::ApproverHost),
        (DEMO_DISKOMINFO_RECEP_EMAIL, diskominfo.id, UserRole::Receptionist),
        ("kadis@diskominfo.local", diskominfo.id, UserRole::Executive),
        (DEMO_BAPPEDA_ADMIN_EMAIL, bappeda.id, UserRole::AgencyAdmin),
        (DEMO_BAPPEDA_HOST_EMAIL, bappeda.id, UserRole::ApproverHost),
        (DEMO_BAPPEDA_RECEP_EMAIL, bappeda.id, UserRole::Receptionist),
        (DEMO_BAPPEDA_EXEC_EMAIL, bappeda.id, UserRole::Executive),
    ] {
        let user = User::query()
            .filter(User::email.eq(email))
            .first()
            .await?
            .expect("seeded staff user must exist");
        assert_eq!(user.agency_id, Some(expected_agency_id));
        assert_eq!(user.role, expected_role);
        assert!(user.is_active);
    }

    Ok(())
}

#[laravel::test]
async fn seeded_demo_supports_real_login_rbac_isolation_kiosk_unlock_tracking_and_exports(
    app: Application,
) -> laravel::Result<()> {
    app.seed(database).await;

    // 1. Public directory & seeded QR tracking + reschedule confirmation.
    app.get("/api/v1/public/agencies")
        .await
        .assert_ok()
        .assert_json_count_at("data", 2);

    app.get("/api/v1/public/agencies/diskominfo")
        .await
        .assert_ok()
        .assert_json_count_at("departments", 4)
        .assert_json_count_at("locations", 2)
        .assert_json_count_at("hosts", 3);

    app.get(format!(
        "/api/v1/public/visits/{DEMO_DISKOMINFO_APPROVED_CODE}?token={DEMO_DISKOMINFO_APPROVED_TOKEN}"
    ))
    .await
    .assert_ok()
    .assert_json_path("data.status", "approved")
    .assert_json_path("has_qr_pass", true)
    .assert_json_count_at("members", 2);

    let qr_svg = app
        .get(format!(
            "/api/v1/public/visits/{DEMO_DISKOMINFO_APPROVED_CODE}/qr?token={DEMO_DISKOMINFO_APPROVED_TOKEN}&format=svg"
        ))
        .await;
    qr_svg.assert_ok();
    assert!(qr_svg.text().contains("<svg"));

    app.post(format!(
        "/api/v1/public/visits/{DEMO_DISKOMINFO_RESCHEDULED_CODE}/confirm-reschedule"
    ))
    .json(json!({ "token": DEMO_DISKOMINFO_RESCHEDULED_TOKEN }))
    .await
    .assert_ok()
    .assert_json_path("data.status", "approved");

    // 2. Super Admin login + Parent overview (no raw PII) + denied on agency operational endpoints.
    let super_login = app
        .post("/api/v1/auth/login")
        .json(json!({
            "email": DEMO_SUPER_ADMIN_EMAIL,
            "password": DEMO_STAFF_PASSWORD,
        }))
        .await;
    super_login.assert_ok().assert_json_path("user.role", "super_admin");

    app.get("/api/v1/parent/reports/overview")
        .with_cookies_from(&super_login)
        .await
        .assert_ok()
        .assert_json_path("totals.total_agencies", 2)
        .assert_json_path("totals.total_visits", 10);

    app.get("/api/v1/parent/audit-logs")
        .with_cookies_from(&super_login)
        .await
        .assert_ok();

    app.get("/api/v1/agency/visits")
        .with_cookies_from(&super_login)
        .await
        .assert_forbidden();

    // 3. Parent Executive can read overview/audit-logs, but cannot create agencies.
    let parent_exec_login = app
        .post("/api/v1/auth/login")
        .json(json!({
            "email": DEMO_PARENT_EXEC_EMAIL,
            "password": DEMO_STAFF_PASSWORD,
        }))
        .await;
    parent_exec_login.assert_ok().assert_json_path("user.role", "executive");

    app.get("/api/v1/parent/reports/overview")
        .with_cookies_from(&parent_exec_login)
        .await
        .assert_ok()
        .assert_json_path("totals.total_visits", 10);

    app.post("/api/v1/parent/agencies")
        .with_cookies_from(&parent_exec_login)
        .json(json!({ "slug": "test", "name": "Test", "short_name": "TST" }))
        .await
        .assert_forbidden();

    // 4. Diskominfo Agency Admin: scoped visits, PDF export, unmask PII with audit log, cross-OPD 404.
    let dki_admin_login = app
        .post("/api/v1/auth/login")
        .json(json!({
            "email": DEMO_DISKOMINFO_ADMIN_EMAIL,
            "password": DEMO_STAFF_PASSWORD,
        }))
        .await;
    dki_admin_login
        .assert_ok()
        .assert_json_path("user.role", "agency_admin");

    app.get("/api/v1/agency/visits")
        .with_cookies_from(&dki_admin_login)
        .await
        .assert_ok()
        .assert_json_count_at("data", 7);

    let dki_submitted = Visit::query()
        .filter(Visit::visit_code.eq(DEMO_DISKOMINFO_SUBMITTED_CODE))
        .first()
        .await?
        .expect("DKI002 exists");
    let bpd_approved = Visit::query()
        .filter(Visit::visit_code.eq(DEMO_BAPPEDA_APPROVED_CODE))
        .first()
        .await?
        .expect("BPD002 exists");

    app.post(format!("/api/v1/agency/visits/{}/unmask-pii", dki_submitted.id))
        .with_cookies_from(&dki_admin_login)
        .json(json!({ "reason": "Verifikasi identitas pemohon demo" }))
        .await
        .assert_ok()
        .assert_json_path("visitor_phone", "081344556677")
        .assert_json_path("id_doc_number", "3273021508950002");

    app.post(format!("/api/v1/agency/visits/{}/unmask-pii", bpd_approved.id))
        .with_cookies_from(&dki_admin_login)
        .json(json!({ "reason": "Percobaan akses lintas OPD" }))
        .await
        .assert_not_found();

    let pdf_export = app
        .get("/api/v1/agency/reports/export?format=pdf")
        .with_cookies_from(&dki_admin_login)
        .await;
    pdf_export
        .assert_ok()
        .assert_header_contains("content-type", "application/pdf");
    assert!(pdf_export.text().starts_with("%PDF-"));

    // 5. Diskominfo Approver Host sees unread notification and can approve DKI002.
    let dki_host_login = app
        .post("/api/v1/auth/login")
        .json(json!({
            "email": DEMO_DISKOMINFO_HOST_APTIKA_EMAIL,
            "password": DEMO_STAFF_PASSWORD,
        }))
        .await;
    dki_host_login.assert_ok();

    app.get("/api/v1/notifications")
        .with_cookies_from(&dki_host_login)
        .await
        .assert_ok()
        .assert_json_path("unread_count", 1);

    app.post(format!("/api/v1/agency/visits/{}/approve", dki_submitted.id))
        .with_cookies_from(&dki_host_login)
        .json(json!({ "note": "Disetujui dalam uji integrasi seeder" }))
        .await
        .assert_ok()
        .assert_json_path("data.status", "approved");

    // 6. Bappeda Executive can access agency report summary but is denied raw visits & unmask.
    let bpd_exec_login = app
        .post("/api/v1/auth/login")
        .json(json!({
            "email": DEMO_BAPPEDA_EXEC_EMAIL,
            "password": DEMO_STAFF_PASSWORD,
        }))
        .await;
    bpd_exec_login.assert_ok();

    app.get("/api/v1/agency/reports/summary")
        .with_cookies_from(&bpd_exec_login)
        .await
        .assert_ok()
        .assert_json_path("totals.total_visits", 3);

    app.get("/api/v1/agency/visits")
        .with_cookies_from(&bpd_exec_login)
        .await
        .assert_forbidden();

    // 7. Bappeda Receptionist checks in BPD002 (no badge required per Bappeda policy).
    let bpd_recep_login = app
        .post("/api/v1/auth/login")
        .json(json!({
            "email": DEMO_BAPPEDA_RECEP_EMAIL,
            "password": DEMO_STAFF_PASSWORD,
        }))
        .await;
    bpd_recep_login.assert_ok();

    app.post(format!("/api/v1/agency/visits/{}/check-in", bpd_approved.id))
        .with_cookies_from(&bpd_recep_login)
        .json(json!({ "actual_guest_count": 3 }))
        .await
        .assert_ok()
        .assert_json_path("data.status", "checked_in")
        .assert_json_path("data.actual_guest_count", 3);

    // 8. Kiosk unlock with seeded PINs for Diskominfo and Bappeda.
    let diskominfo = Agency::query()
        .filter(Agency::slug.eq("diskominfo"))
        .first()
        .await?
        .expect("diskominfo exists");
    let dki_lobby = Location::query()
        .filter(Location::agency_id.eq(diskominfo.id) & Location::name.eq("Lobi Gedung Utama Diskominfo"))
        .first()
        .await?
        .expect("diskominfo lobby exists");

    let kiosk_unlock = app
        .post("/api/v1/kiosk/unlock")
        .json(json!({
            "location_id": dki_lobby.id,
            "pin": DEMO_DISKOMINFO_LOBBY_PIN,
        }))
        .await;
    kiosk_unlock.assert_ok().assert_json_path("agency.slug", "diskominfo");

    app.post("/api/v1/kiosk/scan")
        .with_cookies_from(&kiosk_unlock)
        .json(json!({
            "code": DEMO_DISKOMINFO_APPROVED_CODE,
            "actual_guest_count": 3,
        }))
        .await
        .assert_ok()
        .assert_json_path("action", "checked_in")
        .assert_json_path("visit.status", "checked_in");

    let bappeda = Agency::query()
        .filter(Agency::slug.eq("bappeda"))
        .first()
        .await?
        .expect("bappeda exists");
    let bpd_lobby = Location::query()
        .filter(Location::agency_id.eq(bappeda.id) & Location::name.eq("Lobi Utama Gedung Bappeda"))
        .first()
        .await?
        .expect("bappeda lobby exists");

    app.post("/api/v1/kiosk/unlock")
        .json(json!({
            "location_id": bpd_lobby.id,
            "pin": DEMO_BAPPEDA_LOBBY_PIN,
        }))
        .await
        .assert_ok()
        .assert_json_path("agency.slug", "bappeda");

    Ok(())
}
