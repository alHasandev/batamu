use app::console::{
    ANONYMIZED_MEMBER_NAME, ANONYMIZED_VISITOR_NAME, anonymize_expired_pii, auto_close_eod, expire_visits,
};
use app::models::{
    Agency, AuditLog, Department, Notification, NotificationChannel, NotificationStatus, User, Visit, VisitEvent,
    VisitKind, VisitMember, VisitStatus,
};
use app::services::pii;
use app::services::storage as app_storage;
use laravel::db;
use laravel::model::create;
use laravel::storage::{self, FakeDisk};
use laravel::testing::prelude::*;
use laravel::time::{Dates, Timestamp, ToSpan};

async fn set_visit_created_at(visit_id: laravel::str::Uuid, created_at: Timestamp) -> laravel::Result<()> {
    db::query!("UPDATE visits SET created_at = {created_at} WHERE id = {visit_id}")
        .update()
        .await?;
    Ok(())
}

#[laravel::test]
async fn auto_close_eod_transitions_past_cutoff_and_respects_grace_period_and_timezone(
    app: Application,
) -> laravel::Result<()> {
    // 2026-12-14 is Monday.
    // WIB (UTC+7): close 16:00 + 60 min = 17:00 WIB = 10:00Z.
    // WITA (UTC+8): close 16:00 + 60 min = 17:00 WITA = 09:00Z.
    let before_wib_cutoff: Timestamp = "2026-12-14T09:30:00Z".parse()?;
    app.travel_to(before_wib_cutoff);

    let agency_wib = create!(Agency::factory() {
        slug: "opd-wib-eod",
        operating_hours_json: json!({
            "timezone": "Asia/Jakarta",
            "days": {
                "mon": { "open": "08:00", "close": "16:00" }
            }
        }),
    })
    .await?;
    let dept_wib = Department::factory().for_agency(&agency_wib).create().await?;

    let agency_wita = create!(Agency::factory() {
        slug: "opd-wita-eod",
        operating_hours_json: json!({
            "timezone": "Asia/Makassar",
            "days": {
                "mon": { "open": "08:00", "close": "16:00" }
            }
        }),
    })
    .await?;
    let dept_wita = Department::factory().for_agency(&agency_wita).create().await?;

    let checked_in_ts: Timestamp = "2026-12-14T02:00:00Z".parse()?;

    let mut wib_visit = create!(Visit::factory()
    .for_agency_department(&agency_wib, &dept_wib)
    .visit_kind(VisitKind::Scheduled)
    .status(VisitStatus::CheckedIn) {
        checked_in_at: Some(checked_in_ts),
    })
    .await?;

    let mut wita_visit = create!(Visit::factory()
    .for_agency_department(&agency_wita, &dept_wita)
    .visit_kind(VisitKind::WalkIn)
    .status(VisitStatus::CheckedIn) {
        checked_in_at: Some(checked_in_ts),
    })
    .await?;

    let already_out = create!(Visit::factory()
    .for_agency_department(&agency_wita, &dept_wita)
    .status(VisitStatus::CheckedOut) {
        checked_in_at: Some(checked_in_ts),
        checked_out_at: Some("2026-12-14T04:00:00Z".parse::<Timestamp>()?),
    })
    .await?;

    // At 09:30Z (16:30 WIB, 17:30 WITA), only WITA visit is past cutoff
    let first_report = auto_close_eod().await?;
    assert_eq!(first_report.closed_count, 1);

    wib_visit = Visit::find_or_fail(wib_visit.id).await?;
    wita_visit = Visit::find_or_fail(wita_visit.id).await?;
    let out_after = Visit::find_or_fail(already_out.id).await?;

    assert_eq!(wib_visit.status, VisitStatus::CheckedIn);
    assert_eq!(wita_visit.status, VisitStatus::AutoClosedUnreported);
    assert!(wita_visit.checked_out_at.is_none());
    assert_eq!(out_after.status, VisitStatus::CheckedOut);

    // Advance past WIB cutoff (10:05Z = 17:05 WIB) and invoke console command
    app.travel_to("2026-12-14T10:05:00Z".parse::<Timestamp>()?);
    app.command("visits:auto-close-eod")
        .await
        .assert_successful()
        .assert_error_output_contains("auto_close_eod selesai");

    wib_visit = Visit::find_or_fail(wib_visit.id).await?;
    assert_eq!(wib_visit.status, VisitStatus::AutoClosedUnreported);
    assert!(wib_visit.checked_out_at.is_none());

    let wib_events = VisitEvent::query()
        .filter(VisitEvent::visit_id.eq(wib_visit.id) & VisitEvent::event_type.eq("visit.auto_closed_unreported"))
        .count()
        .await?;
    assert_eq!(wib_events, 1);

    let audit_count = AuditLog::query()
        .filter(AuditLog::action.eq("visit.auto_closed_eod"))
        .count()
        .await?;
    assert_eq!(audit_count, 2);

    Ok(())
}

#[laravel::test]
async fn expire_visits_transitions_overdue_submitted_and_approved_without_touching_active_states(
    app: Application,
) -> laravel::Result<()> {
    // 2026-12-15 08:00 WIB (01:00 UTC)
    app.travel_to("2026-12-15T01:00:00Z".parse::<Timestamp>()?);

    let agency = create!(Agency::factory() {
        slug: "opd-expire",
        operating_hours_json: json!({ "timezone": "Asia/Jakarta" }),
    })
    .await?;
    let dept = Department::factory().for_agency(&agency).create().await?;

    let yesterday_start: Timestamp = "2026-12-14T02:00:00Z".parse()?;
    let yesterday_end: Timestamp = "2026-12-14T04:00:00Z".parse()?;
    let today_start: Timestamp = "2026-12-15T03:00:00Z".parse()?;
    let today_end: Timestamp = "2026-12-15T04:00:00Z".parse()?;

    let mut overdue_submitted = create!(Visit::factory()
        .for_agency_department(&agency, &dept)
        .status(VisitStatus::Submitted)
        .scheduled_window(yesterday_start, yesterday_end) {})
    .await?;

    let mut overdue_approved = create!(Visit::factory()
        .for_agency_department(&agency, &dept)
        .status(VisitStatus::Approved)
        .scheduled_window(yesterday_start, yesterday_end) {})
    .await?;

    let mut today_submitted = create!(Visit::factory()
        .for_agency_department(&agency, &dept)
        .status(VisitStatus::Submitted)
        .scheduled_window(today_start, today_end) {})
    .await?;

    let mut overdue_checked_in = create!(Visit::factory()
    .for_agency_department(&agency, &dept)
    .status(VisitStatus::CheckedIn)
    .scheduled_window(yesterday_start, yesterday_end) {
        checked_in_at: Some(yesterday_start),
    })
    .await?;

    app.command("visits:expire")
        .await
        .assert_successful()
        .assert_error_output_contains("expire_visits selesai");

    overdue_submitted = Visit::find_or_fail(overdue_submitted.id).await?;
    overdue_approved = Visit::find_or_fail(overdue_approved.id).await?;
    today_submitted = Visit::find_or_fail(today_submitted.id).await?;
    overdue_checked_in = Visit::find_or_fail(overdue_checked_in.id).await?;

    assert_eq!(overdue_submitted.status, VisitStatus::Expired);
    assert_eq!(overdue_approved.status, VisitStatus::Expired);
    assert_eq!(today_submitted.status, VisitStatus::Submitted);
    assert_eq!(overdue_checked_in.status, VisitStatus::CheckedIn);

    let expire_events = VisitEvent::query()
        .filter(VisitEvent::agency_id.eq(agency.id) & VisitEvent::event_type.eq("visit.expired"))
        .count()
        .await?;
    assert_eq!(expire_events, 2);

    let audit_count = AuditLog::query()
        .filter(AuditLog::agency_id.eq(Some(agency.id)) & AuditLog::action.eq("visit.expired"))
        .count()
        .await?;
    assert_eq!(audit_count, 2);

    // Direct call idempotent when nothing else is expired
    let noop_report = expire_visits().await?;
    assert_eq!(noop_report.expired_count, 0);

    Ok(())
}

#[laravel::test]
async fn anonymize_expired_pii_scrubs_db_deletes_s3_objects_logs_audit_and_preserves_report_totals(
    app: Application,
) -> laravel::Result<()> {
    let s3: FakeDisk = storage::fake("s3")?;
    let fixed_now: Timestamp = "2026-12-20T03:00:00Z".parse()?;
    app.travel_to(fixed_now);

    let agency = create!(Agency::factory() {
        slug: "opd-uupdp",
        pii_retention_days: 30,
        operating_hours_json: json!({ "timezone": "Asia/Jakarta" }),
    })
    .await?;
    let dept = Department::factory().for_agency(&agency).create().await?;
    let admin = User::factory().agency_admin(&agency).create().await?;

    let raw_token = pii::generate_tracking_token()?;
    let raw_phone = "081277778888";
    let raw_nik = "3273010101880011";
    let raw_email = "siti.retensi@example.com";

    // Expired visit (created 31 days ago)
    let mut expired_visit = create!(Visit::factory()
    .for_agency_department(&agency, &dept)
    .with_pii(raw_phone, raw_nik)
    .status(VisitStatus::CheckedOut) {
        visit_code: "BJM-2026120601",
        tracking_token_hash: Some(pii::hash_tracking_token(&raw_token)),
        visitor_name: "Siti Retensi",
        visitor_email: Some(raw_email.to_owned()),
        actual_guest_count: Some(3),
    })
    .await?;
    let photo_key = app_storage::visit_photo_key(agency.id, expired_visit.id, "png");
    let letter_key = app_storage::visit_letter_key(agency.id, expired_visit.id, "pdf");
    s3.put(&photo_key, b"fake-png-bytes".to_vec()).await?;
    s3.put(&letter_key, b"%PDF-1.4\n%%EOF\n".to_vec()).await?;
    let expired_id = expired_visit.id;
    db::query!(
        "UPDATE visits SET photo_object_key = {photo_key}, letter_object_key = {letter_key} WHERE id = {expired_id}"
    )
    .update()
    .await?;
    set_visit_created_at(expired_visit.id, fixed_now.minus(31.days())).await?;

    let member = create!(VisitMember {
        agency_id: agency.id,
        visit_id: expired_visit.id,
        full_name: "Anggota Rahasia",
        title_or_role: Some("Sekretaris".to_owned()),
    })
    .await?;

    let ext_notif = create!(Notification {
        agency_id: agency.id,
        user_id: None::<laravel::str::Uuid>,
        channel: NotificationChannel::Email,
        recipient: raw_email,
        template: "visit_approved",
        payload_json: json!({
            "visit_id": expired_visit.id,
            "visit_code": "BJM-2026120601",
            "visitor_name": "Siti Retensi"
        }),
        status: NotificationStatus::Sent,
    })
    .await?;

    // Fresh visit (created 10 days ago) — must stay untouched
    let mut fresh_visit = create!(Visit::factory()
    .for_agency_department(&agency, &dept)
    .with_pii("081355556666", "3273010101990022")
    .status(VisitStatus::CheckedOut) {
        visit_code: "BJM-2026120602",
        visitor_name: "Budi Aktif",
        actual_guest_count: Some(2),
    })
    .await?;
    let fresh_photo_key = app_storage::visit_photo_key(agency.id, fresh_visit.id, "png");
    s3.put(&fresh_photo_key, b"keep-me".to_vec()).await?;
    let fresh_id = fresh_visit.id;
    db::query!("UPDATE visits SET photo_object_key = {fresh_photo_key} WHERE id = {fresh_id}")
        .update()
        .await?;
    set_visit_created_at(fresh_visit.id, fixed_now.minus(10.days())).await?;

    // Public tracking works before anonymization
    app.get(format!("/api/v1/public/visits/BJM-2026120601?token={raw_token}"))
        .await
        .assert_ok();

    let report = anonymize_expired_pii().await?;
    assert_eq!(report.anonymized_count, 1);
    assert_eq!(report.deleted_objects_count, 2);

    // Command run is idempotent on already anonymized records
    app.command("visits:anonymize-pii")
        .await
        .assert_successful()
        .assert_error_output_contains("anonymize_expired_pii selesai");

    // Verify S3 deletions & fresh object retention
    s3.assert_missing(&photo_key).await;
    s3.assert_missing(&letter_key).await;
    s3.assert_exists(&fresh_photo_key).await;

    // Verify expired visit scrubbed + tracking token invalidated
    expired_visit = Visit::find_or_fail(expired_visit.id).await?;
    assert_eq!(expired_visit.visitor_name, ANONYMIZED_VISITOR_NAME);
    assert!(expired_visit.tracking_token_hash.is_none());
    assert!(expired_visit.visitor_phone_enc.is_none());
    assert!(expired_visit.visitor_phone_masked.is_none());
    assert!(expired_visit.visitor_email.is_none());
    assert!(expired_visit.id_doc_type.is_none());
    assert!(expired_visit.id_doc_number_enc.is_none());
    assert!(expired_visit.id_doc_number_masked.is_none());
    assert!(expired_visit.photo_object_key.is_none());
    assert!(expired_visit.letter_object_key.is_none());
    assert_eq!(expired_visit.anonymized_at, Some(fixed_now));
    assert_eq!(expired_visit.actual_guest_count, Some(3));

    app.get(format!("/api/v1/public/visits/BJM-2026120601?token={raw_token}"))
        .await
        .assert_not_found();

    // Fresh visit untouched
    fresh_visit = Visit::find_or_fail(fresh_visit.id).await?;
    assert_eq!(fresh_visit.visitor_name, "Budi Aktif");
    assert!(fresh_visit.anonymized_at.is_none());

    // VisitMember & external Notification scrubbed
    let member_after = VisitMember::find_or_fail(member.id).await?;
    assert_eq!(member_after.full_name, ANONYMIZED_MEMBER_NAME);
    assert!(member_after.title_or_role.is_none());
    assert_eq!(member_after.anonymized_at, Some(fixed_now));

    let notif_after = Notification::find_or_fail(ext_notif.id).await?;
    assert_eq!(notif_after.recipient, "[teranonimkan]");
    assert_eq!(notif_after.payload_json["visitor_name"], "Tamu Teranonimkan");

    // AuditLog & VisitEvent recorded with zero raw PII
    let audit = AuditLog::query()
        .filter(
            AuditLog::agency_id.eq(Some(agency.id))
                & AuditLog::action.eq("visit.pii_anonymized")
                & AuditLog::target_id.eq(Some(expired_visit.id)),
        )
        .first()
        .await?
        .expect("audit log must exist");
    let meta_str = audit.metadata_json.to_string();
    assert!(!meta_str.contains("Siti Retensi"));
    assert!(!meta_str.contains(raw_phone));
    assert!(!meta_str.contains(raw_nik));
    assert!(!meta_str.contains(raw_email));

    let events = VisitEvent::query()
        .filter(VisitEvent::visit_id.eq(expired_visit.id) & VisitEvent::event_type.eq("visit.pii_anonymized"))
        .count()
        .await?;
    assert_eq!(events, 1);

    // Aggregate statistical report preserves historical counts after anonymization
    app.get("/api/v1/agency/reports/summary")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_json_path("totals.total_visits", 2)
        .assert_json_path("totals.total_actual_guests", 5)
        .assert_json_path("totals.anonymized_count", 1);

    Ok(())
}
