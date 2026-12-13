use app::models::{
    Agency, Department, Location, Notification, NotificationChannel, User, Visit, VisitEvent, VisitMember, VisitStatus,
};
use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;

fn minimal_pdf_bytes() -> Vec<u8> {
    b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog >>\nendobj\ntrailer\n<< /Root 1 0 R >>\n%%EOF\n".to_vec()
}

#[laravel::test]
async fn full_scheduled_group_lifecycle_delegation_reschedule_and_lobby_checkin_out(
    app: Application,
) -> laravel::Result<()> {
    let _s3 = storage::fake("s3")?;

    let agency = create!(Agency::factory() {
        slug: "bpkad-lifecycle",
        require_letter_for_group: true,
        use_visitor_badge: true,
    })
    .await?;
    let dept_1 = Department::factory().for_agency(&agency).create().await?;
    let dept_2 = Department::factory().for_agency(&agency).create().await?;
    let location = Location::factory().for_agency(&agency).create().await?;

    let host_1 = User::factory().approver_host(&agency).create().await?;
    let host_2 = User::factory().approver_host(&agency).create().await?;
    let receptionist = User::factory().receptionist(&agency).create().await?;

    let other_agency = Agency::factory().create().await?;
    let other_host = User::factory().approver_host(&other_agency).create().await?;

    let members_json = serde_json::to_string(&vec![
        json!({ "full_name": "Anggota Hadir", "title_or_role": "Kabid" }),
        json!({ "full_name": "Anggota Absen", "title_or_role": "Staf" }),
    ])?;

    let submit_res = app
        .post("/api/v1/public/agencies/bpkad-lifecycle/visits")
        .header("accept", "application/json")
        .attach("letter", Attachment::from_data(minimal_pdf_bytes(), "permohonan.pdf"))
        .form([
            ("department_id", dept_1.id.to_string()),
            ("host_user_id", host_1.id.to_string()),
            ("party_type", "group".to_owned()),
            ("visitor_name", "Rombongan Pemkab".to_owned()),
            ("planned_guest_count", "3".to_owned()),
            ("purpose_category", "Koordinasi Anggaran".to_owned()),
            ("scheduled_start_at", "2026-12-14T02:00:00Z".to_owned()),
            ("scheduled_end_at", "2026-12-14T03:00:00Z".to_owned()),
            ("privacy_consent_accepted", "true".to_owned()),
            ("members_json", members_json),
        ])
        .await;
    submit_res.assert_created();

    let created: serde_json::Value = submit_res.json();
    let visit_id = created["visit"]["id"].as_str().expect("visit id");
    let visit_code = created["visit_code"].as_str().expect("visit code");
    let tracking_token = created["tracking_token"].as_str().expect("tracking token");
    let member_1_id = created["members"][0]["id"].as_str().expect("member 1 id");

    // Receptionist cannot approve (403); cross-OPD host gets 404.
    app.post(format!("/api/v1/agency/visits/{visit_id}/approve"))
        .acting_as(&receptionist)
        .json(json!({}))
        .await
        .assert_forbidden();

    app.post(format!("/api/v1/agency/visits/{visit_id}/approve"))
        .acting_as(&other_host)
        .json(json!({}))
        .await
        .assert_not_found();

    // Delegate to dept_2 & host_2.
    app.post(format!("/api/v1/agency/visits/{visit_id}/delegate"))
        .acting_as(&host_1)
        .json(json!({
            "department_id": dept_2.id,
            "host_user_id": host_2.id,
            "note": "Dialihkan ke Bidang Perbendaharaan"
        }))
        .await
        .assert_ok()
        .assert_json_path("data.department_id", dept_2.id.to_string())
        .assert_json_path("data.host_user_id", host_2.id.to_string());

    // Host 2 proposes reschedule -> guest confirms -> approved.
    app.post(format!("/api/v1/agency/visits/{visit_id}/reschedule"))
        .acting_as(&host_2)
        .json(json!({
            "scheduled_start_at": "2026-12-16T02:00:00Z",
            "scheduled_end_at": "2026-12-16T03:30:00Z",
            "reason": "Menyesuaikan jadwal rapat"
        }))
        .await
        .assert_ok()
        .assert_json_path("data.status", "rescheduled");

    app.post(format!(
        "/api/v1/public/visits/{visit_code}/confirm-reschedule?token={tracking_token}"
    ))
    .await
    .assert_ok()
    .assert_json_path("data.status", "approved");

    // Approver cannot perform lobby check-in (403).
    app.post(format!("/api/v1/agency/visits/{visit_id}/check-in"))
        .acting_as(&host_2)
        .json(json!({
            "actual_guest_count": 4,
            "visitor_badge_number": "KTM-042"
        }))
        .await
        .assert_forbidden();

    // Receptionist check-in requires badge number when use_visitor_badge is true.
    app.post(format!("/api/v1/agency/visits/{visit_id}/check-in"))
        .acting_as(&receptionist)
        .json(json!({
            "actual_guest_count": 4,
            "location_id": location.id
        }))
        .await
        .assert_invalid(&["visitor_badge_number"]);

    let badge = format!("/api/v1/agency/visits/{visit_id}/badge");
    app.post(&badge).acting_as(&receptionist).await.assert_status(409);

    // Receptionist completes check-in with actual count, badge number, and member check-in.
    app.post(format!("/api/v1/agency/visits/{visit_id}/check-in"))
        .acting_as(&receptionist)
        .json(json!({
            "actual_guest_count": 4,
            "visitor_badge_number": "KTM-042",
            "location_id": location.id,
            "checked_in_member_ids": [member_1_id],
            "note": "Rombongan lengkap 4 orang"
        }))
        .await
        .assert_ok()
        .assert_json_path("data.status", "checked_in")
        .assert_json_path("data.actual_guest_count", 4)
        .assert_json_path("data.visitor_badge_number", "KTM-042")
        .assert_json_path("members.0.checked_in", true)
        .assert_json_path("members.1.checked_in", false);

    app.post(&badge).acting_as(&host_2).await.assert_forbidden();
    let ticket: serde_json::Value = app.post(&badge).acting_as(&receptionist).await.json();
    let link = format!("/api/v1/badge-print/{}", ticket["token"].as_str().unwrap());
    let card = app.get(&link).await;
    card.assert_ok();
    assert!(card.text().contains("KTM-042"));
    assert!(card.text().contains("value=\"portrait\""));
    assert!(card.text().contains("85,60 × 53,98 mm"));
    assert!(card.text().contains("value=\"custom\""));
    assert!(card.text().contains("<svg"));
    assert!(!card.text().contains("Sertakan foto"));
    app.get(&link).await.assert_not_found();

    let batch = "/api/v1/agency/visit-badges";
    let selection = json!({"visit_ids": [visit_id]});
    app.post(batch)
        .acting_as(&host_2)
        .json(selection.clone())
        .await
        .assert_forbidden();
    app.post(batch)
        .acting_as(&receptionist)
        .json(json!({"visit_ids": [visit_id, visit_id]}))
        .await
        .assert_status(422);
    let ticket: serde_json::Value = app.post(batch).acting_as(&receptionist).json(selection).await.json();
    let link = format!("/api/v1/badge-print/{}", ticket["token"].as_str().unwrap());
    let sheet = app.get(&link).await;
    sheet.assert_ok();
    assert!(sheet.text().contains("KTM-042"));
    assert!(sheet.text().contains("class=\"batch\""));
    assert!(sheet.text().contains("dashed"));
    app.get(&link).await.assert_not_found();

    // Receptionist completes check-out.
    app.post(format!("/api/v1/agency/visits/{visit_id}/check-out"))
        .acting_as(&receptionist)
        .json(json!({ "note": "Kartu tamu dikembalikan" }))
        .await
        .assert_ok()
        .assert_json_path("data.status", "checked_out");
    app.post(&badge).acting_as(&receptionist).await.assert_status(409);

    let detail = app
        .get(format!("/api/v1/agency/visits/{visit_id}"))
        .acting_as(&host_2)
        .await;
    detail.assert_ok();

    let detail_json: serde_json::Value = detail.json();
    let event_types: Vec<&str> = detail_json["events"]
        .as_array()
        .expect("events array")
        .iter()
        .filter_map(|e| e["event_type"].as_str())
        .collect();
    assert_eq!(
        event_types,
        vec![
            "visit.submitted",
            "visit.delegated",
            "visit.rescheduled",
            "visit.reschedule_confirmed",
            "visit.checked_in",
            "visit.checked_out"
        ]
    );

    let checked_in_members = VisitMember::query()
        .filter(VisitMember::visit_id.eq(visit_id.parse::<laravel::str::Uuid>()?) & VisitMember::checked_in.eq(true))
        .count()
        .await?;
    assert_eq!(checked_in_members, 1);

    Ok(())
}

#[laravel::test]
async fn reject_requires_reason_and_receptionist_walk_in_notifies_host(app: Application) -> laravel::Result<()> {
    let agency = create!(Agency::factory() {
        use_visitor_badge: true,
    })
    .await?;
    let dept = Department::factory().for_agency(&agency).create().await?;
    let location = Location::factory().for_agency(&agency).create().await?;
    let host = User::factory().approver_host(&agency).create().await?;
    let receptionist = User::factory().receptionist(&agency).create().await?;

    let visit = Visit::factory()
        .for_agency_department(&agency, &dept)
        .for_host(&host)
        .status(VisitStatus::Submitted)
        .create()
        .await?;

    // Rejection requires a non-empty reason.
    app.post(format!("/api/v1/agency/visits/{}/reject", visit.id))
        .acting_as(&host)
        .json(json!({ "reason": "" }))
        .await
        .assert_invalid(&["reason"]);

    app.post(format!("/api/v1/agency/visits/{}/reject", visit.id))
        .acting_as(&host)
        .json(json!({ "reason": "Tuan Rumah sedang dinas luar kota" }))
        .await
        .assert_ok()
        .assert_json_path("data.status", "rejected");

    // Subsequent approve on rejected visit -> 409 Conflict.
    app.post(format!("/api/v1/agency/visits/{}/approve", visit.id))
        .acting_as(&host)
        .json(json!({}))
        .await
        .assert_status(409);

    // Approver cannot create lobby walk-in (403).
    app.post("/api/v1/agency/visits/walk-in")
        .acting_as(&host)
        .json(json!({
            "department_id": dept.id,
            "party_type": "individual",
            "visitor_name": "Tamu Langsung",
            "purpose_category": "Informasi",
            "privacy_consent_accepted": true
        }))
        .await
        .assert_forbidden();

    // Receptionist walk-in creates CheckedIn visit + event + in-app notification for host.
    let walk_in_res = app
        .post("/api/v1/agency/visits/walk-in")
        .acting_as(&receptionist)
        .json(json!({
            "department_id": dept.id,
            "location_id": location.id,
            "host_user_id": host.id,
            "party_type": "individual",
            "visitor_name": "Ahmad Walkin",
            "visitor_origin": "Masyarakat Umum",
            "visitor_phone": "081355556666",
            "purpose_category": "Layanan Informasi",
            "visitor_badge_number": "KTM-007",
            "privacy_consent_accepted": true
        }))
        .await;

    walk_in_res
        .assert_created()
        .assert_json_path("data.status", "checked_in")
        .assert_json_path("data.visit_kind", "walk_in")
        .assert_json_path("data.visitor_badge_number", "KTM-007")
        .assert_json_path("data.visitor_phone_masked", "0813*****666");

    let walk_in_json: serde_json::Value = walk_in_res.json();
    let walk_in_id: laravel::str::Uuid = walk_in_json["data"]["id"].as_str().expect("walk in id").parse()?;

    let event = VisitEvent::query()
        .filter(VisitEvent::visit_id.eq(walk_in_id) & VisitEvent::event_type.eq("visit.walk_in_checked_in"))
        .first()
        .await?;
    assert!(event.is_some());

    let notif = Notification::query()
        .filter(
            Notification::agency_id.eq(agency.id)
                & Notification::user_id.eq(Some(host.id))
                & Notification::channel.eq(NotificationChannel::InApp)
                & Notification::template.eq("visit.walk_in_arrived"),
        )
        .first()
        .await?;
    assert!(notif.is_some());

    Ok(())
}
