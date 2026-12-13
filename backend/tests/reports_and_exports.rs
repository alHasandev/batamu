use std::io::{Cursor, Read};

use app::models::{Agency, AuditLog, Department, Location, PartyType, User, Visit, VisitKind, VisitStatus};
use app::services::pii;
use app::services::reports::{AgencyReportFilters, ExportFormat, generate_agency_report_export};
use app::services::storage as app_storage;
use laravel::model::{create, update};
use laravel::storage;
use laravel::storage::FakeDisk;
use laravel::testing::prelude::*;
use laravel::time::{Dates, Timestamp};
use zip::ZipArchive;

fn minimal_rgba_png(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("png header");
        let pixels = vec![30u8; (width * height * 4) as usize];
        writer.write_image_data(&pixels).expect("png pixels");
    }
    out
}

async fn upload_fake_logo(s3: &FakeDisk, agency_id: laravel::str::Uuid) -> laravel::Result<String> {
    let key = app_storage::agency_logo_key(agency_id, "png");
    s3.put(&key, minimal_rgba_png(8, 8)).await?;
    Ok(key)
}

#[laravel::test]
async fn agency_reports_summary_aggregates_metrics_filters_and_enforces_rbac(app: Application) -> laravel::Result<()> {
    app.get("/api/v1/agency/reports/summary").await.assert_unauthorized();

    let agency_a = create!(Agency::factory() {
        slug: "diskominfo-report",
        name: "Dinas Komunikasi dan Informatika",
        short_name: "DISKOMINFO",
    })
    .await?;
    let dept_1 = create!(Department::factory().for_agency(&agency_a) {
        name: "Bidang Aplikasi Informatika",
        code: "APTIKA",
    })
    .await?;
    let dept_2 = create!(Department::factory().for_agency(&agency_a) {
        name: "Bidang Statistik",
        code: "STAT",
    })
    .await?;
    let loc_1 = create!(Location::factory().for_agency(&agency_a) {
        name: "Lobi Gedung A",
    })
    .await?;

    let admin_a = User::factory().agency_admin(&agency_a).create().await?;
    let exec_a = User::factory().agency_executive(&agency_a).create().await?;
    let host_a = User::factory().approver_host(&agency_a).create().await?;
    let recep_a = User::factory().receptionist(&agency_a).create().await?;
    let super_admin = User::factory().super_admin().create().await?;
    let parent_exec = User::factory().parent_executive().create().await?;

    let agency_b = Agency::factory().create().await?;
    let dept_b = Department::factory().for_agency(&agency_b).create().await?;
    let _visit_b = Visit::factory()
        .for_agency_department(&agency_b, &dept_b)
        .status(VisitStatus::CheckedOut)
        .create()
        .await?;

    let day_1_start: Timestamp = "2026-12-02T02:00:00Z".parse()?;
    let day_1_end: Timestamp = "2026-12-02T03:00:00Z".parse()?;
    let day_2_start: Timestamp = "2026-12-03T02:00:00Z".parse()?;
    let day_2_end: Timestamp = "2026-12-03T04:00:00Z".parse()?;

    // Visit 1: Scheduled, Individual, CheckedOut, day 1, dept 1, loc 1, 1 actual guest
    let _v1 = create!(Visit::factory()
    .for_agency_department(&agency_a, &dept_1)
    .for_location(&loc_1)
    .for_host(&host_a)
    .visit_kind(VisitKind::Scheduled)
    .party_type(PartyType::Individual)
    .status(VisitStatus::CheckedOut)
    .scheduled_window(day_1_start, day_1_end) {
        purpose_category: "Konsultasi",
        planned_guest_count: 1,
        actual_guest_count: Some(1),
        checked_in_at: Some(day_1_start),
        checked_out_at: Some(day_1_end),
    })
    .await?;

    // Visit 2: WalkIn, Group, AutoClosedUnreported, day 2, dept 2, 3 actual guests
    let _v2 = create!(Visit::factory()
    .for_agency_department(&agency_a, &dept_2)
    .visit_kind(VisitKind::WalkIn)
    .party_type(PartyType::Group)
    .status(VisitStatus::AutoClosedUnreported) {
        purpose_category: "Kunjungan Kerja",
        planned_guest_count: 4,
        actual_guest_count: Some(3),
        scheduled_start_at: Some(day_2_start),
        scheduled_end_at: Some(day_2_end),
        checked_in_at: Some(day_2_start),
    })
    .await?;

    // Visit 3: Scheduled, Individual, Rejected, day 2, dept 1
    let _v3 = create!(Visit::factory()
    .for_agency_department(&agency_a, &dept_1)
    .visit_kind(VisitKind::Scheduled)
    .party_type(PartyType::Individual)
    .status(VisitStatus::Rejected)
    .scheduled_window(day_2_start, day_2_end) {
        purpose_category: "Konsultasi",
        planned_guest_count: 1,
    })
    .await?;

    // Visit 4: WalkIn, Individual, CheckedOut, Anonymized, day 2, dept 1, 2 actual guests
    let _v4 = create!(Visit::factory()
    .for_agency_department(&agency_a, &dept_1)
    .visit_kind(VisitKind::WalkIn)
    .party_type(PartyType::Individual)
    .status(VisitStatus::CheckedOut) {
        visitor_name: "Tamu Teranonimkan",
        tracking_token_hash: None::<String>,
        visitor_phone_enc: None::<Vec<u8>>,
        visitor_phone_masked: None::<String>,
        visitor_email: None::<String>,
        id_doc_number_enc: None::<Vec<u8>>,
        id_doc_number_masked: None::<String>,
        purpose_category: "Rapat Teknis",
        planned_guest_count: 2,
        actual_guest_count: Some(2),
        scheduled_start_at: Some(day_2_start),
        scheduled_end_at: Some(day_2_end),
        checked_in_at: Some(day_2_start),
        checked_out_at: Some(day_2_end),
        anonymized_at: Some(day_2_end),
    })
    .await?;

    for actor in [&recep_a, &host_a, &super_admin, &parent_exec] {
        app.get("/api/v1/agency/reports/summary")
            .acting_as(actor)
            .await
            .assert_forbidden();
    }

    for actor in [&admin_a, &exec_a] {
        let res = app.get("/api/v1/agency/reports/summary").acting_as(actor).await;
        res.assert_ok()
            .assert_json_path("agency.id", agency_a.id.to_string())
            .assert_json_path("totals.total_visits", 4)
            .assert_json_path("totals.total_planned_guests", 8)
            .assert_json_path("totals.total_actual_guests", 6)
            .assert_json_path("totals.scheduled_count", 2)
            .assert_json_path("totals.walk_in_count", 2)
            .assert_json_path("totals.individual_count", 3)
            .assert_json_path("totals.group_count", 1)
            .assert_json_path("totals.approved_or_attended_count", 1)
            .assert_json_path("totals.rejected_count", 1)
            .assert_json_path("totals.approval_rate_percent", 50.0)
            .assert_json_path("totals.auto_closed_unreported_count", 1)
            .assert_json_path("totals.anonymized_count", 1)
            .assert_json_path("by_status.checked_out", 2)
            .assert_json_path("by_status.auto_closed_unreported", 1)
            .assert_json_path("by_status.rejected", 1)
            .assert_json_count_at("by_department", 2)
            .assert_json_count_at("by_location", 2)
            .assert_json_count_at("by_purpose_category", 3)
            .assert_json_count_at("daily_series", 2);
    }

    let filtered = app
        .get(format!(
            "/api/v1/agency/reports/summary?from=2026-12-03&to=2026-12-03&department_id={}&visit_kind=walk_in&status=auto_closed_unreported",
            dept_2.id
        ))
        .acting_as(&admin_a)
        .await;
    filtered
        .assert_ok()
        .assert_json_path("totals.total_visits", 1)
        .assert_json_path("totals.total_actual_guests", 3)
        .assert_json_path("totals.auto_closed_unreported_count", 1);

    app.get("/api/v1/agency/reports/summary?from=2026-12-10&to=2026-12-01")
        .acting_as(&admin_a)
        .await
        .assert_invalid(&["to"]);

    Ok(())
}

#[laravel::test]
async fn parent_reports_overview_aggregates_multi_opd_without_raw_pii(app: Application) -> laravel::Result<()> {
    app.get("/api/v1/parent/reports/overview").await.assert_unauthorized();

    let agency_a = Agency::factory().create().await?;
    let dept_a = Department::factory().for_agency(&agency_a).create().await?;
    let agency_b = create!(Agency::factory().inactive() {
        slug: "bappeda-inactive",
    })
    .await?;
    let dept_b = Department::factory().for_agency(&agency_b).create().await?;

    let super_admin = User::factory().super_admin().create().await?;
    let parent_exec = User::factory().parent_executive().create().await?;
    let admin_a = User::factory().agency_admin(&agency_a).create().await?;
    let exec_a = User::factory().agency_executive(&agency_a).create().await?;
    let host_a = User::factory().approver_host(&agency_a).create().await?;
    let recep_a = User::factory().receptionist(&agency_a).create().await?;

    let secret_name = "Siti Rahmawati Rahasia";
    let secret_phone = "081987654321";
    let secret_nik = "3204010203900088";
    let secret_email = "siti.rahasia@example.com";

    let day_ts: Timestamp = "2026-12-05T03:00:00Z".parse()?;
    let _v_a = create!(Visit::factory()
    .for_agency_department(&agency_a, &dept_a)
    .with_pii(secret_phone, secret_nik)
    .visit_kind(VisitKind::Scheduled)
    .status(VisitStatus::Approved) {
        visitor_name: secret_name,
        visitor_email: Some(secret_email.to_owned()),
        actual_guest_count: Some(2),
        scheduled_start_at: Some(day_ts),
        scheduled_end_at: Some(day_ts),
    })
    .await?;

    let _v_b = create!(Visit::factory()
    .for_agency_department(&agency_b, &dept_b)
    .visit_kind(VisitKind::WalkIn)
    .status(VisitStatus::AutoClosedUnreported) {
        actual_guest_count: Some(3),
        scheduled_start_at: Some(day_ts),
        checked_in_at: Some(day_ts),
    })
    .await?;

    for actor in [&admin_a, &exec_a, &host_a, &recep_a] {
        app.get("/api/v1/parent/reports/overview")
            .acting_as(actor)
            .await
            .assert_forbidden();
    }

    for actor in [&super_admin, &parent_exec] {
        let res = app.get("/api/v1/parent/reports/overview").acting_as(actor).await;
        res.assert_ok()
            .assert_json_path("totals.total_visits", 2)
            .assert_json_path("totals.scheduled_count", 1)
            .assert_json_path("totals.walk_in_count", 1)
            .assert_json_path("totals.total_actual_guests", 5)
            .assert_json_path("totals.auto_closed_unreported_count", 1)
            .assert_json_path("totals.approval_rate_percent", 100.0);

        let body = res.text();
        assert!(!body.contains(secret_name));
        assert!(!body.contains(secret_phone));
        assert!(!body.contains(secret_nik));
        assert!(!body.contains(secret_email));
        assert!(!body.contains("visitor_name"));
    }

    let scoped = app
        .get(format!(
            "/api/v1/parent/reports/overview?agency_id={}&from=2026-12-05&to=2026-12-05",
            agency_a.id
        ))
        .acting_as(&parent_exec)
        .await;
    scoped
        .assert_ok()
        .assert_json_path("totals.total_visits", 1)
        .assert_json_count_at("by_agency", 1)
        .assert_json_path("by_agency.0.agency_id", agency_a.id.to_string());

    Ok(())
}

#[laravel::test]
async fn agency_exports_generate_valid_csv_xlsx_and_pdf_with_kop_logo_and_audit_log(
    app: Application,
) -> laravel::Result<()> {
    let s3 = storage::fake("s3")?;

    let mut agency = create!(Agency::factory() {
        slug: "diskominfo-export",
        name: "Dinas Komunikasi dan Informatika",
        short_name: "DISKOMINFO",
        letterhead_json: json!({
            "header_line_1": "PEMERINTAH KABUPATEN CONTOH",
            "header_line_2": "DINAS KOMUNIKASI DAN INFORMATIKA",
            "address": "Jl. Merdeka No. 10, Kec. Contoh",
            "phone": "(021) 555-0100",
            "email": "diskominfo@contoh.go.id",
            "website": "https://diskominfo.contoh.go.id",
            "footer_note": "Dokumen resmi buku tamu elektronik."
        }),
    })
    .await?;

    let logo_key = upload_fake_logo(&s3, agency.id).await?;
    update!(agency {
        logo_object_key: Some(logo_key),
    })
    .await?;

    let dept = create!(Department::factory().for_agency(&agency) {
        name: "Bidang Persandian",
    })
    .await?;
    let loc = create!(Location::factory().for_agency(&agency) {
        name: "Resepsionis Utama",
    })
    .await?;

    let admin = User::factory().agency_admin(&agency).create().await?;
    let exec = User::factory().agency_executive(&agency).create().await?;
    let recep = User::factory().receptionist(&agency).create().await?;
    let host = User::factory().approver_host(&agency).create().await?;
    let super_admin = User::factory().super_admin().create().await?;

    let raw_phone = "081299887766";
    let raw_nik = "3202010101900077";
    let raw_email = "budi.rahasia@example.com";
    let visit_ts: Timestamp = "2026-12-06T03:00:00Z".parse()?;

    let _visit = create!(Visit::factory()
    .for_agency_department(&agency, &dept)
    .for_location(&loc)
    .for_host(&host)
    .with_pii(raw_phone, raw_nik)
    .status(VisitStatus::CheckedOut) {
        visit_code: "BJM-2026120603",
        visitor_name: "Budi Hartono",
        visitor_origin: Some("=1+1".to_owned()),
        visitor_email: Some(raw_email.to_owned()),
        purpose_category: "Koordinasi Sistem",
        planned_guest_count: 1,
        actual_guest_count: Some(1),
        visitor_badge_number: Some("KT-09".to_owned()),
        scheduled_start_at: Some(visit_ts),
        scheduled_end_at: Some(visit_ts),
        checked_in_at: Some(visit_ts),
        checked_out_at: Some(visit_ts),
    })
    .await?;

    // RBAC & query validation
    app.get("/api/v1/agency/reports/export?format=csv")
        .await
        .assert_unauthorized();

    for actor in [&recep, &host, &super_admin] {
        app.get("/api/v1/agency/reports/export?format=csv")
            .acting_as(actor)
            .await
            .assert_forbidden();
    }

    app.get("/api/v1/agency/reports/export?format=docx")
        .acting_as(&admin)
        .await
        .assert_invalid(&["format"]);

    let book = "/api/v1/agency/reports/logbook";
    app.get(book).acting_as(&exec).await.assert_forbidden();
    app.get(format!("{book}?search=budi&status=checked_out"))
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_json_path("data.0.visit.visit_code", "BJM-2026120603")
        .assert_json_path("has_next", false)
        .assert_json_missing_path("data.0.visit.visitor_email");
    for filter in ["page=2", "search=Absent", "status=submitted", "to=2000-01-01"] {
        app.get(format!("{book}?{filter}"))
            .acting_as(&admin)
            .await
            .assert_ok()
            .assert_json_count_at("data", 0);
    }

    // 1. CSV download via HTTP for AgencyAdmin (includes Buku Tamu with masked PII & formula neutralization)
    let today_stamp = laravel::now()
        .in_tz("Asia/Jakarta")
        .expect("valid Asia/Jakarta tz")
        .format("%Y%m%d");
    let csv_filename = format!("laporan-kunjungan-diskominfo-export-{today_stamp}.csv");
    let csv_res = app
        .get("/api/v1/agency/reports/export?format=csv&search=budi")
        .acting_as(&admin)
        .await;
    csv_res
        .assert_ok()
        .assert_download(&csv_filename)
        .assert_header_contains("content-type", "text/csv")
        .assert_header_contains("cache-control", "no-store");

    let csv_text = csv_res.text();
    assert!(csv_text.contains("visit_code,tanggal_kunjungan"));
    assert!(csv_text.contains("BJM-2026120603"));
    assert!(csv_text.contains("Budi Hartono"));
    assert!(csv_text.contains("'=1+1"));
    assert!(csv_text.contains(&pii::mask_phone(raw_phone)));
    assert!(csv_text.contains(&pii::mask_id_doc_number(raw_nik)));
    assert!(!csv_text.contains(raw_phone));
    assert!(!csv_text.contains(raw_nik));
    assert!(!csv_text.contains(raw_email));

    // CSV download via HTTP for Executive (aggregate only, zero individual rows)
    let exec_csv = app
        .get("/api/v1/agency/reports/export?format=csv")
        .acting_as(&exec)
        .await;
    exec_csv.assert_ok().assert_download(&csv_filename);
    let exec_csv_text = exec_csv.text();
    assert!(exec_csv_text.contains("bagian,kategori,total_kunjungan"));
    assert!(exec_csv_text.contains("RINGKASAN,Total OPD,1,1,0,1,0"));
    assert!(!exec_csv_text.contains("Budi Hartono"));
    assert!(!exec_csv_text.contains("BJM-2026120603"));

    // 2. XLSX download via HTTP + binary Zip/XML verification
    let xlsx_filename = format!("laporan-kunjungan-diskominfo-export-{today_stamp}.xlsx");
    let xlsx_res = app
        .get("/api/v1/agency/reports/export?format=xlsx")
        .acting_as(&admin)
        .await;
    xlsx_res
        .assert_ok()
        .assert_download(&xlsx_filename)
        .assert_header_contains(
            "content-type",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        );
    assert!(xlsx_res.text().starts_with("PK"));

    let admin_xlsx =
        generate_agency_report_export(&agency, &admin, &AgencyReportFilters::default(), ExportFormat::Xlsx).await?;
    assert!(admin_xlsx.include_visitor_details);
    assert_eq!(admin_xlsx.row_count, 1);

    let mut admin_zip = ZipArchive::new(Cursor::new(&admin_xlsx.bytes)).expect("valid xlsx zip");
    let mut workbook_xml = String::new();
    admin_zip
        .by_name("xl/workbook.xml")
        .expect("xl/workbook.xml")
        .read_to_string(&mut workbook_xml)
        .expect("read workbook.xml");
    assert!(workbook_xml.contains("Ringkasan"));
    assert!(workbook_xml.contains("Buku Tamu"));

    let mut shared_strings = String::new();
    admin_zip
        .by_name("xl/sharedStrings.xml")
        .expect("xl/sharedStrings.xml")
        .read_to_string(&mut shared_strings)
        .expect("read sharedStrings.xml");
    assert!(shared_strings.contains("Budi Hartono"));
    assert!(shared_strings.contains(&pii::mask_phone(raw_phone)));
    assert!(shared_strings.contains(&pii::mask_id_doc_number(raw_nik)));
    assert!(!shared_strings.contains(raw_phone));
    assert!(!shared_strings.contains(raw_nik));
    assert!(!shared_strings.contains(raw_email));

    let exec_xlsx =
        generate_agency_report_export(&agency, &exec, &AgencyReportFilters::default(), ExportFormat::Xlsx).await?;
    assert!(!exec_xlsx.include_visitor_details);
    let mut exec_zip = ZipArchive::new(Cursor::new(&exec_xlsx.bytes)).expect("valid exec xlsx zip");
    let mut exec_workbook_xml = String::new();
    exec_zip
        .by_name("xl/workbook.xml")
        .expect("exec workbook.xml")
        .read_to_string(&mut exec_workbook_xml)
        .expect("read exec workbook.xml");
    assert!(exec_workbook_xml.contains("Ringkasan"));
    assert!(!exec_workbook_xml.contains("Buku Tamu"));

    // 3. PDF download via HTTP + kop OPD letterhead + embedded S3 logo verification
    let pdf_filename = format!("laporan-kunjungan-diskominfo-export-{today_stamp}.pdf");
    let pdf_res = app
        .get("/api/v1/agency/reports/export?format=pdf")
        .acting_as(&admin)
        .await;
    pdf_res
        .assert_ok()
        .assert_download(&pdf_filename)
        .assert_header_contains("content-type", "application/pdf")
        .assert_header_contains("cache-control", "no-store");
    let pdf_res_text = pdf_res.text();
    assert!(pdf_res_text.starts_with("%PDF-"));
    assert!(pdf_res_text.contains("%%EOF"));

    let admin_pdf =
        generate_agency_report_export(&agency, &admin, &AgencyReportFilters::default(), ExportFormat::Pdf).await?;
    let pdf_raw = String::from_utf8_lossy(&admin_pdf.bytes);
    assert!(pdf_raw.starts_with("%PDF-1.7"));
    assert!(pdf_raw.contains("%%EOF"));
    assert!(pdf_raw.contains("/Logo"));
    assert!(pdf_raw.contains("/Subtype /Image"));
    assert!(pdf_raw.contains("/SMask"));
    assert!(pdf_raw.contains("PEMERINTAH KABUPATEN CONTOH"));
    assert!(pdf_raw.contains("DINAS KOMUNIKASI DAN INFORMATIKA"));
    assert!(pdf_raw.contains("LAPORAN REKAPITULASI & BUKU TAMU KUNJUNGAN"));
    assert!(pdf_raw.contains("Budi Hartono"));
    assert!(pdf_raw.contains(&pii::mask_phone(raw_phone)));
    assert!(pdf_raw.contains(&pii::mask_id_doc_number(raw_nik)));
    assert!(!pdf_raw.contains(raw_phone));
    assert!(!pdf_raw.contains(raw_nik));
    assert!(!pdf_raw.contains(raw_email));

    let exec_pdf =
        generate_agency_report_export(&agency, &exec, &AgencyReportFilters::default(), ExportFormat::Pdf).await?;
    let exec_pdf_raw = String::from_utf8_lossy(&exec_pdf.bytes);
    assert!(exec_pdf_raw.contains("LAPORAN REKAPITULASI KUNJUNGAN"));
    assert!(!exec_pdf_raw.contains("Budi Hartono"));

    // 4. Mandatory AuditLog entries recorded for all 4 HTTP export calls
    let audit_logs = AuditLog::query()
        .filter(AuditLog::agency_id.eq(Some(agency.id)) & AuditLog::action.eq("report.exported"))
        .get()
        .await?;
    assert_eq!(audit_logs.len(), 4);

    let formats: Vec<&str> = audit_logs
        .iter()
        .filter_map(|log| log.metadata_json.get("format").and_then(|v| v.as_str()))
        .collect();
    assert!(formats.contains(&"csv"));
    assert!(formats.contains(&"xlsx"));
    assert!(formats.contains(&"pdf"));

    Ok(())
}
