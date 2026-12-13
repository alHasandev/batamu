use app::models::{Agency, Department, Location, User, Visit, VisitMember, VisitStatus};
use laravel::hash;
use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;

fn minimal_pdf_bytes() -> Vec<u8> {
    b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog >>\nendobj\ntrailer\n<< /Root 1 0 R >>\n%%EOF\n".to_vec()
}

#[laravel::test]
async fn public_directory_and_agency_detail_exclude_inactive_and_sensitive_fields(
    app: Application,
) -> laravel::Result<()> {
    let agency_a = create!(Agency::factory() {
        slug: "dinas-kominfo-test",
        name: "Dinas Komunikasi dan Informatika",
        short_name: "DISKOMINFO",
    })
    .await?;
    let _inactive_agency = create!(Agency::factory().inactive() {
        slug: "dinas-nonaktif",
        name: "Dinas Nonaktif",
        short_name: "NONAKTIF",
    })
    .await?;

    let active_dept = Department::factory().for_agency(&agency_a).create().await?;
    let _inactive_dept = Department::factory().for_agency(&agency_a).inactive().create().await?;

    let pin_hash = hash::make("123456").await?;
    let active_loc = Location::factory()
        .for_agency(&agency_a)
        .with_kiosk_pin_hash(pin_hash.as_str())
        .create()
        .await?;
    let _inactive_loc = Location::factory().for_agency(&agency_a).inactive().create().await?;

    let host = User::factory().approver_host(&agency_a).create().await?;
    let receptionist = User::factory().receptionist(&agency_a).create().await?;
    let inactive_host = User::factory().approver_host(&agency_a).inactive().create().await?;

    app.get("/api/v1/public/agencies?q=Komunikasi")
        .await
        .assert_ok()
        .assert_json_count_at("data", 1)
        .assert_json_path("data.0.slug", "dinas-kominfo-test");

    app.get("/api/v1/public/agencies/dinas-nonaktif")
        .await
        .assert_not_found();

    let detail = app.get("/api/v1/public/agencies/dinas-kominfo-test").await;
    detail
        .assert_ok()
        .assert_json_path("agency.id", agency_a.id.to_string())
        .assert_json_count_at("departments", 1)
        .assert_json_path("departments.0.id", active_dept.id.to_string())
        .assert_json_count_at("locations", 1)
        .assert_json_path("locations.0.id", active_loc.id.to_string())
        .assert_json_missing_path("locations.0.kiosk_pin_hash")
        .assert_json_count_at("hosts", 1)
        .assert_json_path("hosts.0.id", host.id.to_string())
        .assert_json_missing_path("hosts.0.email")
        .assert_json_missing_path("hosts.0.nip")
        .assert_json_missing_path("hosts.0.password_hash");

    let body = detail.text();
    assert!(!body.contains(&receptionist.id.to_string()));
    assert!(!body.contains(&inactive_host.id.to_string()));

    Ok(())
}

#[laravel::test]
async fn public_submission_validates_consent_group_letter_cross_opd_and_uploads_to_s3(
    app: Application,
) -> laravel::Result<()> {
    let s3 = storage::fake("s3")?;

    let agency_a = create!(Agency::factory() {
        slug: "bappeda-test",
        require_letter_for_group: true,
    })
    .await?;
    let dept_a = Department::factory().for_agency(&agency_a).create().await?;
    let loc_a = Location::factory().for_agency(&agency_a).create().await?;
    let host_a = User::factory().approver_host(&agency_a).create().await?;

    let agency_b = Agency::factory().create().await?;
    let dept_b = Department::factory().for_agency(&agency_b).create().await?;

    // Missing UU PDP privacy consent -> 422.
    app.post("/api/v1/public/agencies/bappeda-test/visits")
        .json(json!({
            "department_id": dept_a.id,
            "party_type": "individual",
            "visitor_name": "Siti Aminah",
            "purpose_category": "Konsultasi",
            "scheduled_start_at": "2026-12-14T02:00:00Z",
            "scheduled_end_at": "2026-12-14T03:00:00Z",
            "privacy_consent_accepted": false
        }))
        .await
        .assert_invalid(&["privacy_consent_accepted"]);

    // Group visit without letter when require_letter_for_group is true -> 422.
    app.post("/api/v1/public/agencies/bappeda-test/visits")
        .json(json!({
            "department_id": dept_a.id,
            "party_type": "group",
            "visitor_name": "Ketua Rombongan",
            "planned_guest_count": 5,
            "purpose_category": "Studi Banding",
            "scheduled_start_at": "2026-12-14T02:00:00Z",
            "scheduled_end_at": "2026-12-14T03:00:00Z",
            "privacy_consent_accepted": true
        }))
        .await
        .assert_invalid(&["letter"]);

    // Cross-OPD department must be rejected.
    app.post("/api/v1/public/agencies/bappeda-test/visits")
        .json(json!({
            "department_id": dept_b.id,
            "party_type": "individual",
            "visitor_name": "Siti Aminah",
            "purpose_category": "Konsultasi",
            "scheduled_start_at": "2026-12-14T02:00:00Z",
            "scheduled_end_at": "2026-12-14T03:00:00Z",
            "privacy_consent_accepted": true
        }))
        .await
        .assert_invalid(&["department_id"]);

    // Valid individual submission inside operating hours -> 201 Created, zero warnings.
    let indiv_res = app
        .post("/api/v1/public/agencies/bappeda-test/visits")
        .json(json!({
            "department_id": dept_a.id,
            "location_id": loc_a.id,
            "host_user_id": host_a.id,
            "party_type": "individual",
            "visitor_name": "Siti Aminah",
            "visitor_origin": "Pemkot Bandung",
            "visitor_phone": "081234567890",
            "visitor_email": "SITI@PEMKOT.GO.ID",
            "id_doc_type": "ktp",
            "id_doc_number": "3273010101900001",
            "purpose_category": "Koordinasi",
            "purpose_detail": "Pembahasan SPBE",
            "scheduled_start_at": "2026-12-14T02:00:00Z",
            "scheduled_end_at": "2026-12-14T03:00:00Z",
            "privacy_consent_accepted": true
        }))
        .await;

    indiv_res
        .assert_created()
        .assert_json_path("visit.status", "submitted")
        .assert_json_path("visit.party_type", "individual")
        .assert_json_path("visit.visitor_phone_masked", "0812*****890")
        .assert_json_path("visit.id_doc_number_masked", "3273********0001")
        .assert_json_count_at("warnings", 0);

    // Valid group multipart submission with PDF letter, PNG photo, and members_json -> 201 Created.
    let members_json = serde_json::to_string(&vec![
        json!({ "full_name": "Anggota Satu", "title_or_role": "Analis" }),
        json!({ "full_name": "Anggota Dua", "title_or_role": "Pranata Komputer" }),
    ])?;

    let group_res = app
        .post("/api/v1/public/agencies/bappeda-test/visits")
        .header("accept", "application/json")
        .attach("letter", Attachment::from_data(minimal_pdf_bytes(), "surat-tugas.pdf"))
        .attach("photo", Attachment::fake_image("ketua.png", 160, 160))
        .form([
            ("department_id", dept_a.id.to_string()),
            ("location_id", loc_a.id.to_string()),
            ("party_type", "group".to_owned()),
            ("visitor_name", "Drs. Hendra Wijaya".to_owned()),
            ("visitor_origin", "Dinas Kominfo Kab. Garut".to_owned()),
            ("planned_guest_count", "4".to_owned()),
            ("purpose_category", "Studi Banding".to_owned()),
            ("scheduled_start_at", "2026-12-15T02:00:00Z".to_owned()),
            ("scheduled_end_at", "2026-12-15T04:00:00Z".to_owned()),
            ("privacy_consent_accepted", "true".to_owned()),
            ("members_json", members_json),
        ])
        .await;

    group_res
        .assert_created()
        .assert_json_path("visit.party_type", "group")
        .assert_json_path("visit.planned_guest_count", 4)
        .assert_json_path("visit.has_letter", true)
        .assert_json_path("visit.has_photo", true)
        .assert_json_count_at("members", 2);

    let group_json: serde_json::Value = group_res.json();
    let group_visit_id = group_json["visit"]["id"].as_str().expect("group visit id");
    s3.assert_exists(&format!(
        "agencies/{}/visits/{}/letter.pdf",
        agency_a.id, group_visit_id
    ))
    .await;
    s3.assert_exists(&format!("agencies/{}/visits/{}/photo.png", agency_a.id, group_visit_id))
        .await;

    let saved_members = VisitMember::query()
        .filter(VisitMember::visit_id.eq(group_visit_id.parse::<laravel::str::Uuid>()?))
        .count()
        .await?;
    assert_eq!(saved_members, 2);

    Ok(())
}

#[laravel::test]
async fn public_submission_emits_non_blocking_schedule_warnings_without_leaking_pii(
    app: Application,
) -> laravel::Result<()> {
    let agency = create!(Agency::factory() {
        slug: "inspektorat-test",
    })
    .await?;
    let dept = Department::factory().for_agency(&agency).create().await?;
    let host = User::factory().approver_host(&agency).create().await?;

    let existing_start: laravel::time::Timestamp = "2026-12-14T02:00:00Z".parse()?;
    let existing_end: laravel::time::Timestamp = "2026-12-14T03:30:00Z".parse()?;

    let _existing = create!(Visit::factory()
        .for_agency_department(&agency, &dept)
        .for_host(&host)
        .status(VisitStatus::Approved)
        .scheduled_window(existing_start, existing_end)
        .with_pii("081999888777", "3273010101880001") {
        visitor_name: "Budi Rahasia",
    })
    .await?;

    // Monday 09:30 - 16:30 WIB (overlaps existing visit AND ends after 16:00 close).
    let res = app
        .post("/api/v1/public/agencies/inspektorat-test/visits")
        .json(json!({
            "department_id": dept.id,
            "host_user_id": host.id,
            "party_type": "individual",
            "visitor_name": "Rina Pertiwi",
            "purpose_category": "Konsultasi",
            "scheduled_start_at": "2026-12-14T02:30:00Z",
            "scheduled_end_at": "2026-12-14T09:30:00Z",
            "privacy_consent_accepted": true
        }))
        .await;

    res.assert_created().assert_json_count_at("warnings", 2);

    let json: serde_json::Value = res.json();
    let codes: Vec<&str> = json["warnings"]
        .as_array()
        .expect("warnings array")
        .iter()
        .filter_map(|w| w["code"].as_str())
        .collect();
    assert!(codes.contains(&"outside_operating_hours"));
    assert!(codes.contains(&"host_schedule_conflict"));

    let raw_body = res.text();
    assert!(!raw_body.contains("Budi Rahasia"));
    assert!(!raw_body.contains("081999888777"));

    Ok(())
}

#[laravel::test]
async fn public_tracking_qr_confirm_reschedule_and_cancel_enforce_token_and_state_rules(
    app: Application,
) -> laravel::Result<()> {
    let agency = create!(Agency::factory() {
        slug: "disdukcapil-test",
    })
    .await?;
    let dept = Department::factory().for_agency(&agency).create().await?;
    let approver = User::factory().approver_host(&agency).create().await?;

    let create_res = app
        .post("/api/v1/public/agencies/disdukcapil-test/visits")
        .json(json!({
            "department_id": dept.id,
            "host_user_id": approver.id,
            "party_type": "individual",
            "visitor_name": "Dewi Sartika",
            "visitor_phone": "081211112222",
            "purpose_category": "Koordinasi",
            "scheduled_start_at": "2026-12-14T02:00:00Z",
            "scheduled_end_at": "2026-12-14T03:00:00Z",
            "privacy_consent_accepted": true
        }))
        .await;
    create_res.assert_created();

    let created: serde_json::Value = create_res.json();
    let visit_id = created["visit"]["id"].as_str().expect("visit id");
    let visit_code = created["visit_code"].as_str().expect("visit code");
    let token = created["tracking_token"].as_str().expect("tracking token");

    // Wrong tracking token -> 404.
    app.get(format!("/api/v1/public/visits/{visit_code}?token=wrong-token"))
        .await
        .assert_not_found();

    // Valid token while submitted -> 200 OK, no QR yet (409).
    app.get(format!("/api/v1/public/visits/{visit_code}?token={token}"))
        .await
        .assert_ok()
        .assert_json_path("data.status", "submitted")
        .assert_json_path("can_cancel", true)
        .assert_json_path("can_confirm_reschedule", false)
        .assert_json_path("has_qr_pass", false)
        .assert_json_path("data.visitor_phone_masked", "0812*****222");

    app.get(format!("/api/v1/public/visits/{visit_code}/qr?token={token}"))
        .await
        .assert_status(409);

    // Approver proposes reschedule -> guest confirms -> status becomes approved & QR pass unlocks.
    app.post(format!("/api/v1/agency/visits/{visit_id}/reschedule"))
        .acting_as(&approver)
        .json(json!({
            "scheduled_start_at": "2026-12-15T02:00:00Z",
            "scheduled_end_at": "2026-12-15T03:00:00Z",
            "reason": "Penyesuaian rapat pimpinan"
        }))
        .await
        .assert_ok()
        .assert_json_path("data.status", "rescheduled");

    app.post(format!(
        "/api/v1/public/visits/{visit_code}/confirm-reschedule?token={token}"
    ))
    .await
    .assert_ok()
    .assert_json_path("data.status", "approved")
    .assert_json_path("has_qr_pass", true);

    let svg_res = app
        .get(format!("/api/v1/public/visits/{visit_code}/qr?token={token}"))
        .await;
    svg_res.assert_ok();
    assert!(svg_res.header("content-type").unwrap_or("").contains("image/svg+xml"));
    assert!(svg_res.text().contains("<svg"));

    let png_res = app
        .get(format!(
            "/api/v1/public/visits/{visit_code}/qr?token={token}&format=png"
        ))
        .await;
    png_res
        .assert_ok()
        .assert_header("content-type", "image/png")
        .assert_header("cache-control", "no-store");
    let png_text = png_res.text();
    assert!(png_text.contains("PNG\r\n\x1a\n") && png_text.contains("IHDR") && png_text.contains("IEND"));

    // Guest can cancel a submitted/approved visit, and duplicate cancel returns 409.
    let cancel_res = app
        .post(format!("/api/v1/public/visits/{visit_code}/cancel"))
        .json(json!({
            "token": token,
            "reason": "Berhalangan hadir"
        }))
        .await;
    cancel_res
        .assert_ok()
        .assert_json_path("data.status", "cancelled")
        .assert_json_path("can_cancel", false);

    app.post(format!("/api/v1/public/visits/{visit_code}/cancel"))
        .json(json!({ "token": token }))
        .await
        .assert_status(409);

    Ok(())
}

#[laravel::test]
async fn monthly_visit_codes_skip_existing_numbers_and_reset_each_month(_app: Application) -> laravel::Result<()> {
    use laravel::db;
    create!(Visit::factory() { visit_code: "BJM-2026120001".to_owned() }).await?;
    let dec = db::query!("SELECT next_visit_code('202612')")
        .scalar::<String>()
        .await?;
    let jan = db::query!("SELECT next_visit_code('202701')")
        .scalar::<String>()
        .await?;
    assert_eq!(dec.as_deref(), Some("BJM-2026120002"));
    assert_eq!(jan.as_deref(), Some("BJM-2027010001"));
    db::query!("UPDATE visit_code_counters SET last_number = 9999 WHERE period = '202612'")
        .update()
        .await?;
    let full = db::query!("SELECT next_visit_code('202612') IS NULL")
        .scalar::<bool>()
        .await?;
    assert_eq!(full, Some(true));
    Ok(())
}
