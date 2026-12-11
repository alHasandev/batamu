use app::models::{
    Agency, AuditLog, Department, Location, MeetingRoom, Notification, NotificationChannel, User, Visit, VisitStatus,
};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::json;

#[laravel::test]
async fn meeting_rooms_crud_isolation_and_public_filtering_work_correctly(app: Application) -> laravel::Result<()> {
    let agency_a = create!(Agency::factory() {
        slug: "opd-ruang-a",
        name: "OPD Ruang A",
        short_name: "OPD-A",
        require_letter_for_group: false,
    })
    .await?;
    let dept_a = Department::factory().for_agency(&agency_a).create().await?;
    let loc_a = Location::factory().for_agency(&agency_a).create().await?;

    let admin_a = User::factory().agency_admin(&agency_a).create().await?;
    let recep_a = User::factory().receptionist(&agency_a).create().await?;

    let agency_b = Agency::factory().create().await?;
    let admin_b = User::factory().agency_admin(&agency_b).create().await?;

    // Receptionist cannot create rooms (403)
    app.post("/api/v1/agency/meeting-rooms")
        .acting_as(&recep_a)
        .json(json!({
            "location_id": loc_a.id,
            "name": "Ruang Rapat 1",
            "code": "RR-01",
            "capacity": 12
        }))
        .await
        .assert_forbidden();

    // Admin A creates public room & VIP-only room
    let create_public = app
        .post("/api/v1/agency/meeting-rooms")
        .acting_as(&admin_a)
        .json(json!({
            "location_id": loc_a.id,
            "name": "Ruang Rapat Koordinasi",
            "code": "rr-kord",
            "floor_label": "Lantai 2",
            "capacity": 10,
            "facilities": ["Proyektor", "Audio"],
            "is_vip_only": false
        }))
        .await;
    create_public.assert_status(201);
    let public_room_id = create_public.json()["data"]["id"].as_str().expect("room id").to_owned();
    assert_eq!(create_public.json()["data"]["code"], json!("RR-KORD"));

    let create_vip = app
        .post("/api/v1/agency/meeting-rooms")
        .acting_as(&admin_a)
        .json(json!({
            "location_id": loc_a.id,
            "name": "Ruang Jamuan VIP",
            "code": "RR-VIP",
            "capacity": 6,
            "is_vip_only": true
        }))
        .await;
    create_vip.assert_status(201);
    let vip_room_id = create_vip.json()["data"]["id"]
        .as_str()
        .expect("vip room id")
        .to_owned();

    // Cross-OPD admin B gets 404 when updating OPD A's room
    app.put(format!("/api/v1/agency/meeting-rooms/{public_room_id}"))
        .acting_as(&admin_b)
        .json(json!({ "name": "Diretas" }))
        .await
        .assert_not_found();

    // Public agency detail lists only non-VIP active rooms
    let pub_detail = app.get("/api/v1/public/agencies/opd-ruang-a").await;
    pub_detail.assert_ok();
    let pub_rooms = pub_detail.json()["meeting_rooms"].as_array().unwrap().clone();
    assert_eq!(pub_rooms.len(), 1);
    assert_eq!(pub_rooms[0]["code"], json!("RR-KORD"));

    // Public visit submission rejects VIP-only room (422)
    app.post("/api/v1/public/agencies/opd-ruang-a/visits")
        .json(json!({
            "department_id": dept_a.id,
            "meeting_room_id": vip_room_id,
            "party_type": "individual",
            "visitor_name": "Tamu Umum",
            "purpose_category": "Koordinasi",
            "scheduled_start_at": "2026-12-15T02:00:00Z",
            "scheduled_end_at": "2026-12-15T03:00:00Z",
            "privacy_consent_accepted": true
        }))
        .await
        .assert_unprocessable();

    // Public visit submission with public room + capacity warning succeeds non-blocking
    let submitted = app
        .post("/api/v1/public/agencies/opd-ruang-a/visits")
        .json(json!({
            "department_id": dept_a.id,
            "meeting_room_id": public_room_id,
            "party_type": "group",
            "planned_guest_count": 15,
            "visitor_name": "Ketua Rombongan",
            "purpose_category": "Rapat / Audiensi",
            "scheduled_start_at": "2026-12-15T02:00:00Z",
            "scheduled_end_at": "2026-12-15T03:00:00Z",
            "privacy_consent_accepted": true
        }))
        .await;
    submitted.assert_status(201);
    let warnings = submitted.json()["warnings"].as_array().unwrap().clone();
    assert!(
        warnings
            .iter()
            .any(|w| w["code"] == json!("meeting_room_capacity_exceeded"))
    );

    Ok(())
}

#[laravel::test]
async fn room_conflict_blocks_approval_unless_forced_and_vip_protocol_notifies_lobby(
    app: Application,
) -> laravel::Result<()> {
    let agency = Agency::factory().create().await?;
    let dept = Department::factory().for_agency(&agency).create().await?;
    let loc = Location::factory().for_agency(&agency).create().await?;
    let room = MeetingRoom::factory()
        .for_agency_location(&agency, &loc)
        .create()
        .await?;

    let host = User::factory().approver_host(&agency).create().await?;
    let protocol_officer = User::factory().approver_host(&agency).create().await?;
    let recep = User::factory().receptionist(&agency).create().await?;

    let start: Timestamp = "2026-12-16T02:00:00Z".parse()?;
    let end: Timestamp = "2026-12-16T03:30:00Z".parse()?;

    let _existing_approved = create!(Visit::factory()
    .for_agency_department(&agency, &dept)
    .for_location(&loc)
    .for_host(&host)
    .status(VisitStatus::Approved)
    .scheduled_window(start, end) {
        visit_code: "VST-20261216-ROOM01".to_owned(),
        meeting_room_id: Some(room.id),
    })
    .await?;

    let candidate = create!(Visit::factory()
    .for_agency_department(&agency, &dept)
    .for_location(&loc)
    .for_host(&host)
    .status(VisitStatus::Submitted)
    .scheduled_window(start, end) {
        visit_code: "VST-20261216-ROOM02".to_owned(),
        meeting_room_id: Some(room.id),
    })
    .await?;

    // Approving overlapping room booking without force_room_conflict -> 409
    app.post(format!("/api/v1/agency/visits/{}/approve", candidate.id))
        .acting_as(&host)
        .json(json!({
            "meeting_room_id": room.id
        }))
        .await
        .assert_status(409);

    // Forcing room conflict + setting VIP protocol sends priority alert to receptionist & protocol officer
    let approved = app
        .post(format!("/api/v1/agency/visits/{}/approve", candidate.id))
        .acting_as(&host)
        .json(json!({
            "meeting_room_id": room.id,
            "force_room_conflict": true,
            "is_vip": true,
            "vip_tier": "vvip",
            "protocol_officer_user_id": protocol_officer.id,
            "parking_slot": "VIP-01",
            "protocol_notes": "Siapkan penyambutan di pintu utama."
        }))
        .await;
    approved.assert_ok();
    let approved_json = approved.json();
    assert_eq!(approved_json["data"]["is_vip"], json!(true));
    assert_eq!(approved_json["data"]["vip_tier"], json!("vvip"));
    assert_eq!(approved_json["data"]["parking_slot"], json!("VIP-01"));

    // Verify in-app and email VIP alert sent to receptionist & protocol officer
    let vip_in_app_notifs = Notification::query()
        .filter(
            Notification::agency_id.eq(agency.id)
                & Notification::template.eq("visit.vip_alert")
                & Notification::channel.eq(NotificationChannel::InApp)
                & Notification::user_id.eq(Some(recep.id)),
        )
        .count()
        .await?;
    assert_eq!(vip_in_app_notifs, 1);

    let vip_email_notifs = Notification::query()
        .filter(
            Notification::agency_id.eq(agency.id)
                & Notification::template.eq("visit.vip_alert")
                & Notification::channel.eq(NotificationChannel::Email)
                & Notification::user_id.eq(Some(recep.id)),
        )
        .count()
        .await?;
    assert_eq!(vip_email_notifs, 1);

    let officer_notifs = Notification::query()
        .filter(
            Notification::agency_id.eq(agency.id)
                & Notification::template.eq("visit.vip_alert")
                & Notification::channel.eq(NotificationChannel::InApp)
                & Notification::user_id.eq(Some(protocol_officer.id)),
        )
        .count()
        .await?;
    assert_eq!(officer_notifs, 1);

    // Update protocol via PATCH /protocol and verify audit log + room availability endpoint
    let updated_proto = app
        .patch(format!("/api/v1/agency/visits/{}/protocol", candidate.id))
        .acting_as(&host)
        .json(json!({
            "parking_slot": "VIP-02",
            "protocol_notes": "Pindah parkir ke lobi timur."
        }))
        .await;
    updated_proto.assert_ok();
    assert_eq!(updated_proto.json()["data"]["parking_slot"], json!("VIP-02"));

    let audit_count = AuditLog::query()
        .filter(AuditLog::agency_id.eq(Some(agency.id)) & AuditLog::action.eq("visit.vip_protocol_updated"))
        .count()
        .await?;
    assert_eq!(audit_count, 1);

    let avail = app
        .get("/api/v1/agency/meeting-rooms/availability?date=2026-12-16")
        .acting_as(&recep)
        .await;
    avail.assert_ok();
    let slots = avail.json()["data"][0]["booked_slots"].as_array().unwrap().clone();
    assert_eq!(slots.len(), 2);

    Ok(())
}
