use laravel::db;
use laravel::hash;
use laravel::model::{create, update};
use laravel::str::Uuid;
use laravel::time::{Dates, Timestamp, ToSpan};
use serde_json::json;

use crate::actions::audit::{AuditEntry, record_audit_log};
use crate::actions::visits::{CURRENT_PRIVACY_POLICY_VERSION, encrypt_and_mask_pii, record_visit_event};
use crate::domain::ikm::{IkmScores, calculate_survey_metrics};
use crate::models::{
    Agency, Department, IdDocType, Location, MeetingRoom, Notification, NotificationChannel, NotificationStatus,
    PartyType, SurveyChannel, User, UserRole, VipTier, Visit, VisitKind, VisitMember, VisitStatus, VisitSurvey,
};
use crate::services::pii;

pub const DEMO_STAFF_PASSWORD: &str = "PortalDemo2026!";

pub const DEMO_SUPER_ADMIN_EMAIL: &str = "superadmin@portal-tamu.local";
pub const DEMO_PARENT_EXEC_EMAIL: &str = "pimpinan.induk@portal-tamu.local";

pub const DEMO_DISKOMINFO_ADMIN_EMAIL: &str = "admin@diskominfo.local";
pub const DEMO_DISKOMINFO_HOST_APTIKA_EMAIL: &str = "budi.aptika@diskominfo.local";
pub const DEMO_DISKOMINFO_HOST_SEKRET_EMAIL: &str = "dewi.sekret@diskominfo.local";
pub const DEMO_DISKOMINFO_RECEP_EMAIL: &str = "resepsionis@diskominfo.local";
pub const DEMO_DISKOMINFO_EXEC_EMAIL: &str = "kadis@diskominfo.local";
pub const DEMO_DISKOMINFO_LOBBY_PIN: &str = "123456";
pub const DEMO_DISKOMINFO_CC_PIN: &str = "654321";

pub const DEMO_BAPPEDA_ADMIN_EMAIL: &str = "admin@bappeda.local";
pub const DEMO_BAPPEDA_HOST_EMAIL: &str = "reza.perencanaan@bappeda.local";
pub const DEMO_BAPPEDA_RECEP_EMAIL: &str = "resepsionis@bappeda.local";
pub const DEMO_BAPPEDA_EXEC_EMAIL: &str = "kaban@bappeda.local";
pub const DEMO_BAPPEDA_LOBBY_PIN: &str = "246810";

pub const DEMO_DISKOMINFO_APPROVED_CODE: &str = "VST-20261211-DKI001";
pub const DEMO_DISKOMINFO_APPROVED_TOKEN: &str = "demo-token-diskominfo-approved-001";
pub const DEMO_DISKOMINFO_SUBMITTED_CODE: &str = "VST-20261211-DKI002";
pub const DEMO_DISKOMINFO_SUBMITTED_TOKEN: &str = "demo-token-diskominfo-submitted-002";
pub const DEMO_DISKOMINFO_RESCHEDULED_CODE: &str = "VST-20261211-DKI003";
pub const DEMO_DISKOMINFO_RESCHEDULED_TOKEN: &str = "demo-token-diskominfo-rescheduled-003";
pub const DEMO_DISKOMINFO_CHECKED_IN_CODE: &str = "VST-20261211-DKI004";

pub const DEMO_BAPPEDA_SUBMITTED_CODE: &str = "VST-20261211-BPD001";
pub const DEMO_BAPPEDA_SUBMITTED_TOKEN: &str = "demo-token-bappeda-submitted-001";
pub const DEMO_BAPPEDA_APPROVED_CODE: &str = "VST-20261211-BPD002";
pub const DEMO_BAPPEDA_APPROVED_TOKEN: &str = "demo-token-bappeda-approved-002";

struct AgencySpec<'a> {
    slug: &'a str,
    name: &'a str,
    short_name: &'a str,
    letterhead_json: serde_json::Value,
    operating_hours_json: serde_json::Value,
    require_letter_for_group: bool,
    use_visitor_badge: bool,
    pii_retention_days: i32,
}

struct UserSpec<'a> {
    agency_id: Option<Uuid>,
    department_id: Option<Uuid>,
    role: UserRole,
    nip: &'a str,
    email: &'a str,
    full_name: &'a str,
    job_title: &'a str,
}

struct VisitMemberSeed<'a> {
    full_name: &'a str,
    title_or_role: &'a str,
    checked_in: bool,
}

struct DemoVisitSpec<'a> {
    agency_id: Uuid,
    department_id: Uuid,
    location_id: Option<Uuid>,
    host_user_id: Option<Uuid>,
    visit_code: &'a str,
    tracking_token: Option<&'a str>,
    visit_kind: VisitKind,
    party_type: PartyType,
    status: VisitStatus,
    visitor_name: &'a str,
    visitor_origin: &'a str,
    visitor_phone: &'a str,
    visitor_email: Option<&'a str>,
    id_doc_type: Option<IdDocType>,
    id_doc_number: Option<&'a str>,
    planned_guest_count: i32,
    actual_guest_count: Option<i32>,
    purpose_category: &'a str,
    purpose_detail: &'a str,
    scheduled_start_at: Option<Timestamp>,
    scheduled_end_at: Option<Timestamp>,
    visitor_badge_number: Option<&'a str>,
    checked_in_at: Option<Timestamp>,
    checked_in_by: Option<Uuid>,
    checked_out_at: Option<Timestamp>,
    checked_out_by: Option<Uuid>,
    members: Vec<VisitMemberSeed<'a>>,
    event_type: &'a str,
    event_actor_id: Option<Uuid>,
    event_note: Option<&'a str>,
    notify_user: Option<(Uuid, &'a str, &'a str)>,
}

fn standard_operating_hours(open_time: &str, close_mon_thu: &str, close_fri: &str) -> serde_json::Value {
    json!({
        "timezone": "Asia/Jakarta",
        "days": {
            "mon": { "open": open_time, "close": close_mon_thu },
            "tue": { "open": open_time, "close": close_mon_thu },
            "wed": { "open": open_time, "close": close_mon_thu },
            "thu": { "open": open_time, "close": close_mon_thu },
            "fri": { "open": open_time, "close": close_fri }
        }
    })
}

async fn ensure_agency(spec: AgencySpec<'_>, actor_user_id: Option<Uuid>) -> laravel::Result<Agency> {
    if let Some(existing) = Agency::query().filter(Agency::slug.eq(spec.slug)).first().await? {
        return Ok(existing);
    }

    let agency = create!(Agency {
        slug: spec.slug.to_owned(),
        name: spec.name.to_owned(),
        short_name: spec.short_name.to_owned(),
        logo_object_key: None::<String>,
        letterhead_json: spec.letterhead_json,
        operating_hours_json: spec.operating_hours_json,
        require_letter_for_group: spec.require_letter_for_group,
        use_visitor_badge: spec.use_visitor_badge,
        pii_retention_days: spec.pii_retention_days,
        is_active: true,
    })
    .await?;

    record_audit_log(AuditEntry {
        agency_id: Some(agency.id),
        actor_user_id,
        action: "agency.created".to_owned(),
        target_type: "agency".to_owned(),
        target_id: Some(agency.id),
        metadata_json: json!({
            "slug": agency.slug,
            "name": agency.name,
            "short_name": agency.short_name,
            "source": "demo_seeder",
        }),
        ip_address: None,
        user_agent: Some("seeder/demo".to_owned()),
    })
    .await?;

    Ok(agency)
}

async fn ensure_department(
    agency: &Agency,
    code: &str,
    name: &str,
    parent_id: Option<Uuid>,
) -> laravel::Result<Department> {
    if let Some(existing) = Department::query()
        .filter(Department::agency_id.eq(agency.id) & Department::code.eq(code))
        .first()
        .await?
    {
        return Ok(existing);
    }

    create!(Department {
        agency_id: agency.id,
        parent_id,
        name: name.to_owned(),
        code: code.to_owned(),
        is_active: true,
    })
    .await
}

async fn ensure_location(agency: &Agency, name: &str, address: &str, kiosk_pin: &str) -> laravel::Result<Location> {
    if let Some(existing) = Location::query()
        .filter(Location::agency_id.eq(agency.id) & Location::name.eq(name))
        .first()
        .await?
    {
        return Ok(existing);
    }

    let pin_hash = hash::make(kiosk_pin).await?.as_str().to_owned();
    create!(Location {
        agency_id: agency.id,
        name: name.to_owned(),
        address: Some(address.to_owned()),
        kiosk_pin_hash: Some(pin_hash),
        is_active: true,
    })
    .await
}

#[allow(clippy::too_many_arguments)]
async fn ensure_meeting_room(
    agency: &Agency,
    location: &Location,
    code: &str,
    name: &str,
    floor_label: &str,
    capacity: i32,
    facilities: &[&str],
    is_vip_only: bool,
) -> laravel::Result<MeetingRoom> {
    if let Some(existing) = MeetingRoom::query()
        .filter(MeetingRoom::agency_id.eq(agency.id) & MeetingRoom::code.eq(code))
        .first()
        .await?
    {
        return Ok(existing);
    }

    create!(MeetingRoom {
        agency_id: agency.id,
        location_id: location.id,
        name: name.to_owned(),
        code: code.to_owned(),
        floor_label: Some(floor_label.to_owned()),
        capacity,
        facilities_json: json!(facilities),
        is_vip_only,
        is_active: true,
    })
    .await
}

async fn ensure_user(spec: UserSpec<'_>) -> laravel::Result<(User, bool)> {
    let email = spec.email.trim().to_lowercase();
    if let Some(existing) = User::query().filter(User::email.eq(&email)).first().await? {
        return Ok((existing, false));
    }

    let user = create!(User {
        agency_id: spec.agency_id,
        department_id: spec.department_id,
        role: spec.role,
        nip: Some(spec.nip.to_owned()),
        email,
        full_name: spec.full_name.to_owned(),
        job_title: Some(spec.job_title.to_owned()),
        password_hash: DEMO_STAFF_PASSWORD,
        is_active: true,
    })
    .await?;

    Ok((user, true))
}

async fn ensure_demo_visit(spec: DemoVisitSpec<'_>) -> laravel::Result<()> {
    if Visit::query()
        .filter(Visit::visit_code.eq(spec.visit_code))
        .exists()
        .await?
    {
        return Ok(());
    }

    let pii_fields = encrypt_and_mask_pii(Some(spec.visitor_phone), spec.id_doc_number)?;
    let tracking_token_hash = spec.tracking_token.map(pii::hash_tracking_token);
    let now = laravel::now().timestamp();

    let visit = create!(Visit {
        agency_id: spec.agency_id,
        department_id: spec.department_id,
        location_id: spec.location_id,
        meeting_room_id: None::<Uuid>,
        host_user_id: spec.host_user_id,
        visit_code: spec.visit_code.to_owned(),
        tracking_token_hash,
        visit_kind: spec.visit_kind,
        party_type: spec.party_type,
        status: spec.status,
        is_vip: false,
        vip_tier: None::<VipTier>,
        protocol_officer_user_id: None::<Uuid>,
        protocol_notes: None::<String>,
        parking_slot: None::<String>,
        vip_priority_notified_at: None::<Timestamp>,
        visitor_name: spec.visitor_name.to_owned(),
        visitor_origin: Some(spec.visitor_origin.to_owned()),
        visitor_phone_enc: pii_fields.visitor_phone_enc,
        visitor_phone_masked: pii_fields.visitor_phone_masked,
        visitor_email: spec.visitor_email.map(str::to_owned),
        id_doc_type: spec.id_doc_type,
        id_doc_number_enc: pii_fields.id_doc_number_enc,
        id_doc_number_masked: pii_fields.id_doc_number_masked,
        photo_object_key: None::<String>,
        planned_guest_count: spec.planned_guest_count,
        actual_guest_count: spec.actual_guest_count,
        purpose_category: spec.purpose_category.to_owned(),
        purpose_detail: Some(spec.purpose_detail.to_owned()),
        letter_object_key: None::<String>,
        scheduled_start_at: spec.scheduled_start_at,
        scheduled_end_at: spec.scheduled_end_at,
        visitor_badge_number: spec.visitor_badge_number.map(str::to_owned),
        checked_in_at: spec.checked_in_at,
        checked_in_by: spec.checked_in_by,
        checked_out_at: spec.checked_out_at,
        checked_out_by: spec.checked_out_by,
        privacy_consent_at: now,
        privacy_policy_version: CURRENT_PRIVACY_POLICY_VERSION.to_owned(),
        anonymized_at: None::<Timestamp>,
    })
    .await?;

    for member in spec.members {
        create!(VisitMember {
            visit_id: visit.id,
            agency_id: visit.agency_id,
            full_name: member.full_name.to_owned(),
            title_or_role: Some(member.title_or_role.to_owned()),
            checked_in: member.checked_in,
            anonymized_at: None::<Timestamp>,
        })
        .await?;
    }

    record_visit_event(
        visit.id,
        visit.agency_id,
        spec.event_type,
        spec.event_actor_id,
        spec.event_note.map(str::to_owned),
        json!({ "source": "demo_seeder" }),
    )
    .await?;

    if let Some((user_id, recipient_email, template)) = spec.notify_user {
        create!(Notification {
            agency_id: visit.agency_id,
            user_id: Some(user_id),
            channel: NotificationChannel::InApp,
            recipient: recipient_email.to_owned(),
            template: template.to_owned(),
            payload_json: json!({
                "visit_id": visit.id,
                "visit_code": visit.visit_code,
                "visitor_name": visit.visitor_name,
                "visitor_origin": visit.visitor_origin,
                "party_type": visit.party_type,
                "status": visit.status,
                "department_id": visit.department_id,
                "location_id": visit.location_id,
            }),
            status: NotificationStatus::Sent,
            read_at: None::<Timestamp>,
            sent_at: Some(now),
            last_error: None::<String>,
        })
        .await?;
    }

    Ok(())
}

async fn ensure_demo_survey(
    visit_code: &str,
    scores: IkmScores,
    comment: &str,
    channel: SurveyChannel,
) -> laravel::Result<()> {
    let Some(visit) = Visit::query().filter(Visit::visit_code.eq(visit_code)).first().await? else {
        return Ok(());
    };
    if VisitSurvey::query()
        .filter(VisitSurvey::visit_id.eq(visit.id))
        .exists()
        .await?
    {
        return Ok(());
    }
    let metrics = calculate_survey_metrics(&scores);
    let submitted_at = visit.checked_out_at.unwrap_or_else(|| laravel::now().timestamp());

    create!(VisitSurvey {
        agency_id: visit.agency_id,
        department_id: visit.department_id,
        visit_id: visit.id,
        u1_persyaratan: scores.u1_persyaratan,
        u2_prosedur: scores.u2_prosedur,
        u3_waktu: scores.u3_waktu,
        u4_biaya: scores.u4_biaya,
        u5_produk: scores.u5_produk,
        u6_kompetensi: scores.u6_kompetensi,
        u7_perilaku: scores.u7_perilaku,
        u8_pengaduan: scores.u8_pengaduan,
        u9_sarana: scores.u9_sarana,
        nrr_score: metrics.nrr_score,
        ikm_value: metrics.ikm_value,
        service_grade: metrics.service_grade,
        feedback_comment: Some(comment.to_owned()),
        submitted_channel: channel,
        submitted_at,
    })
    .await?;

    Ok(())
}

async fn ensure_demo_visit_room_and_vip(
    visit_code: &str,
    room: &MeetingRoom,
    is_vip: bool,
    vip_tier: Option<VipTier>,
    protocol_officer_user_id: Option<Uuid>,
    parking_slot: Option<&str>,
    protocol_notes: Option<&str>,
) -> laravel::Result<()> {
    let Some(mut visit) = Visit::query().filter(Visit::visit_code.eq(visit_code)).first().await? else {
        return Ok(());
    };
    if visit.meeting_room_id.is_some() || visit.is_vip {
        return Ok(());
    }
    let now = laravel::now().timestamp();
    update!(visit {
        meeting_room_id: Some(room.id),
        location_id: Some(room.location_id),
        is_vip,
        vip_tier,
        protocol_officer_user_id,
        parking_slot: parking_slot.map(str::to_owned),
        protocol_notes: protocol_notes.map(str::to_owned),
        vip_priority_notified_at: is_vip.then_some(now),
    })
    .await?;
    Ok(())
}
fn wib_ts(date: laravel::time::civil::Date, hour: i8, minute: i8) -> Timestamp {
    date.at(hour, minute, 0, 0)
        .in_tz("Asia/Jakarta")
        .map(|z| z.timestamp())
        .unwrap_or_else(|_| laravel::now().timestamp())
}

pub async fn seed_demo_portal() -> laravel::Result<()> {
    db::transaction(async |_| {
        let (super_admin, super_created) = ensure_user(UserSpec {
            agency_id: None,
            department_id: None,
            role: UserRole::SuperAdmin,
            nip: "198704122011011004",
            email: DEMO_SUPER_ADMIN_EMAIL,
            full_name: "Raka Pratama, S.Kom., M.T.",
            job_title: "Super Admin Portal Induk",
        })
        .await?;

        let (_parent_exec, _) = ensure_user(UserSpec {
            agency_id: None,
            department_id: None,
            role: UserRole::Executive,
            nip: "197508172000031002",
            email: DEMO_PARENT_EXEC_EMAIL,
            full_name: "Dr. Hendra Wijaya, M.Si.",
            job_title: "Sekretaris Daerah (Pimpinan Portal Induk)",
        })
        .await?;

        if super_created {
            record_audit_log(AuditEntry {
                agency_id: None,
                actor_user_id: Some(super_admin.id),
                action: "system.demo_seeded".to_owned(),
                target_type: "system".to_owned(),
                target_id: None,
                metadata_json: json!({ "environment": "demo" }),
                ip_address: None,
                user_agent: Some("seeder/demo".to_owned()),
            })
            .await?;
        }

        // OPD 1: Dinas Komunikasi dan Informatika (DISKOMINFO)
        let diskominfo = ensure_agency(
            AgencySpec {
                slug: "diskominfo",
                name: "Dinas Komunikasi dan Informatika",
                short_name: "DISKOMINFO",
                letterhead_json: json!({
                    "header_line_1": "PEMERINTAH DAERAH",
                    "header_line_2": "DINAS KOMUNIKASI DAN INFORMATIKA",
                    "address": "Jl. Merdeka Barat No. 10, Komplek Perkantoran Pemda",
                    "phone": "(022) 4201234",
                    "email": "sekretariat@diskominfo.local",
                    "website": "https://diskominfo.pemda.local",
                    "footer_note": "Dokumen resmi DISKOMINFO — Portal Tamu Digital Multi-OPD (UU PDP)."
                }),
                operating_hours_json: standard_operating_hours("08:00", "16:00", "16:30"),
                require_letter_for_group: true,
                use_visitor_badge: true,
                pii_retention_days: 365,
            },
            Some(super_admin.id),
        )
        .await?;

        let dki_sekret = ensure_department(&diskominfo, "SEKRET", "Sekretariat Dinas", None).await?;
        let dki_umum = ensure_department(
            &diskominfo,
            "UMUM",
            "Subbagian Umum dan Kepegawaian",
            Some(dki_sekret.id),
        )
        .await?;
        let dki_aptika = ensure_department(&diskominfo, "APTIKA", "Bidang Aplikasi Informatika", None).await?;
        let dki_ikp = ensure_department(&diskominfo, "IKP", "Bidang Informasi dan Komunikasi Publik", None).await?;

        let dki_lobby = ensure_location(
            &diskominfo,
            "Lobi Gedung Utama Diskominfo",
            "Gedung A Lantai 1, Jl. Merdeka Barat No. 10",
            DEMO_DISKOMINFO_LOBBY_PIN,
        )
        .await?;
        let dki_cc = ensure_location(
            &diskominfo,
            "Pos Layanan Command Center",
            "Gedung B Sayap Timur, Ruang NOC & Command Center",
            DEMO_DISKOMINFO_CC_PIN,
        )
        .await?;

        let (dki_admin, dki_admin_created) = ensure_user(UserSpec {
            agency_id: Some(diskominfo.id),
            department_id: Some(dki_umum.id),
            role: UserRole::AgencyAdmin,
            nip: "198905102014022001",
            email: DEMO_DISKOMINFO_ADMIN_EMAIL,
            full_name: "Siti Rahmawati, S.Kom.",
            job_title: "Admin OPD Diskominfo",
        })
        .await?;
        if dki_admin_created {
            record_audit_log(AuditEntry {
                agency_id: Some(diskominfo.id),
                actor_user_id: Some(super_admin.id),
                action: "agency.admin_user_created".to_owned(),
                target_type: "user".to_owned(),
                target_id: Some(dki_admin.id),
                metadata_json: json!({ "agency_slug": diskominfo.slug, "email": dki_admin.email }),
                ip_address: None,
                user_agent: Some("seeder/demo".to_owned()),
            })
            .await?;
        }

        let (dki_host_aptika, _) = ensure_user(UserSpec {
            agency_id: Some(diskominfo.id),
            department_id: Some(dki_aptika.id),
            role: UserRole::ApproverHost,
            nip: "198303152009011003",
            email: DEMO_DISKOMINFO_HOST_APTIKA_EMAIL,
            full_name: "Budi Santoso, S.T., M.Kom.",
            job_title: "Kepala Bidang Aplikasi Informatika",
        })
        .await?;
        let (dki_host_sekret, _) = ensure_user(UserSpec {
            agency_id: Some(diskominfo.id),
            department_id: Some(dki_umum.id),
            role: UserRole::ApproverHost,
            nip: "198611202012012002",
            email: DEMO_DISKOMINFO_HOST_SEKRET_EMAIL,
            full_name: "Dewi Lestari, S.Sos.",
            job_title: "Kasubbag Umum & Tata Usaha",
        })
        .await?;
        let (dki_recep, _) = ensure_user(UserSpec {
            agency_id: Some(diskominfo.id),
            department_id: Some(dki_umum.id),
            role: UserRole::Receptionist,
            nip: "199402082019031005",
            email: DEMO_DISKOMINFO_RECEP_EMAIL,
            full_name: "Andi Saputra",
            job_title: "Petugas Meja Resepsionis",
        })
        .await?;
        let (_dki_exec, _) = ensure_user(UserSpec {
            agency_id: Some(diskominfo.id),
            department_id: None,
            role: UserRole::Executive,
            nip: "197209011998031001",
            email: DEMO_DISKOMINFO_EXEC_EMAIL,
            full_name: "Ir. Agus Setiawan, M.T.",
            job_title: "Kepala Dinas Komunikasi dan Informatika",
        })
        .await?;

        // OPD 2: Badan Perencanaan Pembangunan Daerah (BAPPEDA)
        let bappeda = ensure_agency(
            AgencySpec {
                slug: "bappeda",
                name: "Badan Perencanaan Pembangunan Daerah",
                short_name: "BAPPEDA",
                letterhead_json: json!({
                    "header_line_1": "PEMERINTAH DAERAH",
                    "header_line_2": "BADAN PERENCANAAN PEMBANGUNAN DAERAH",
                    "address": "Jl. Diponegoro No. 22, Kawasan Perkantoran Terpadu",
                    "phone": "(022) 4205678",
                    "email": "tu@bappeda.local",
                    "website": "https://bappeda.pemda.local",
                    "footer_note": "Dokumen resmi BAPPEDA — Portal Tamu Digital Multi-OPD (UU PDP)."
                }),
                operating_hours_json: standard_operating_hours("07:30", "16:00", "16:30"),
                require_letter_for_group: false,
                use_visitor_badge: false,
                pii_retention_days: 180,
            },
            Some(super_admin.id),
        )
        .await?;

        let bpd_sekret = ensure_department(&bappeda, "SEKRET", "Sekretariat Badan", None).await?;
        let bpd_perencanaan = ensure_department(&bappeda, "PERENCANAAN", "Bidang Perencanaan & Evaluasi", None).await?;
        let _bpd_litbang = ensure_department(&bappeda, "LITBANG", "Bidang Penelitian dan Pengembangan", None).await?;

        let bpd_lobby = ensure_location(
            &bappeda,
            "Lobi Utama Gedung Bappeda",
            "Jl. Diponegoro No. 22 Lantai 1",
            DEMO_BAPPEDA_LOBBY_PIN,
        )
        .await?;

        let (bpd_admin, bpd_admin_created) = ensure_user(UserSpec {
            agency_id: Some(bappeda.id),
            department_id: Some(bpd_sekret.id),
            role: UserRole::AgencyAdmin,
            nip: "199003142015032004",
            email: DEMO_BAPPEDA_ADMIN_EMAIL,
            full_name: "Nadia Kusuma, S.E.",
            job_title: "Admin OPD Bappeda",
        })
        .await?;
        if bpd_admin_created {
            record_audit_log(AuditEntry {
                agency_id: Some(bappeda.id),
                actor_user_id: Some(super_admin.id),
                action: "agency.admin_user_created".to_owned(),
                target_type: "user".to_owned(),
                target_id: Some(bpd_admin.id),
                metadata_json: json!({ "agency_slug": bappeda.slug, "email": bpd_admin.email }),
                ip_address: None,
                user_agent: Some("seeder/demo".to_owned()),
            })
            .await?;
        }

        let (bpd_host, _) = ensure_user(UserSpec {
            agency_id: Some(bappeda.id),
            department_id: Some(bpd_perencanaan.id),
            role: UserRole::ApproverHost,
            nip: "198407222010011006",
            email: DEMO_BAPPEDA_HOST_EMAIL,
            full_name: "Reza Mahendra, S.P., M.URP.",
            job_title: "Kepala Bidang Perencanaan & Evaluasi",
        })
        .await?;
        let (bpd_recep, _) = ensure_user(UserSpec {
            agency_id: Some(bappeda.id),
            department_id: Some(bpd_sekret.id),
            role: UserRole::Receptionist,
            nip: "199506182020122007",
            email: DEMO_BAPPEDA_RECEP_EMAIL,
            full_name: "Tari Wulandari",
            job_title: "Petugas Lobi Bappeda",
        })
        .await?;
        let (_bpd_exec, _) = ensure_user(UserSpec {
            agency_id: Some(bappeda.id),
            department_id: None,
            role: UserRole::Executive,
            nip: "197012051996032001",
            email: DEMO_BAPPEDA_EXEC_EMAIL,
            full_name: "Dra. Ratna Permatasari, M.Si.",
            job_title: "Kepala Badan Perencanaan Pembangunan Daerah",
        })
        .await?;

        // Representative demo visits across lifecycle states
        let now_zoned = laravel::now();
        let now_wib = now_zoned
            .in_tz("Asia/Jakarta")
            .unwrap_or_else(|_| now_zoned.in_tz("UTC").expect("UTC valid"));
        let today = now_wib.date();
        let tomorrow = today.tomorrow().unwrap_or(today);
        let yesterday = today.yesterday().unwrap_or(today);
        let recent_checkin = now_zoned.minus(25.minutes()).timestamp();

        ensure_demo_visit(DemoVisitSpec {
            agency_id: diskominfo.id,
            department_id: dki_aptika.id,
            location_id: Some(dki_lobby.id),
            host_user_id: Some(dki_host_aptika.id),
            visit_code: DEMO_DISKOMINFO_APPROVED_CODE,
            tracking_token: Some(DEMO_DISKOMINFO_APPROVED_TOKEN),
            visit_kind: VisitKind::Scheduled,
            party_type: PartyType::Group,
            status: VisitStatus::Approved,
            visitor_name: "Rina Kartika",
            visitor_origin: "Diskominfo Kab. Sumedang",
            visitor_phone: "081290001122",
            visitor_email: Some("rina.kartika@sumedang.go.id"),
            id_doc_type: Some(IdDocType::Ktp),
            id_doc_number: Some("3211041205910004"),
            planned_guest_count: 3,
            actual_guest_count: None,
            purpose_category: "Koordinasi",
            purpose_detail: "Studi tiru arsitektur SPBE dan integrasi portal layanan.",
            scheduled_start_at: Some(wib_ts(today, 10, 0)),
            scheduled_end_at: Some(wib_ts(today, 11, 30)),
            visitor_badge_number: None,
            checked_in_at: None,
            checked_in_by: None,
            checked_out_at: None,
            checked_out_by: None,
            members: vec![
                VisitMemberSeed {
                    full_name: "Fajar Nugroho",
                    title_or_role: "Pranata Komputer Ahli Muda",
                    checked_in: false,
                },
                VisitMemberSeed {
                    full_name: "Sari Puspita",
                    title_or_role: "Analis Kebijakan SPBE",
                    checked_in: false,
                },
            ],
            event_type: "visit.approved",
            event_actor_id: Some(dki_host_aptika.id),
            event_note: Some("Disetujui untuk pertemuan di Ruang Rapat Aptika."),
            notify_user: None,
        })
        .await?;

        ensure_demo_visit(DemoVisitSpec {
            agency_id: diskominfo.id,
            department_id: dki_aptika.id,
            location_id: Some(dki_lobby.id),
            host_user_id: Some(dki_host_aptika.id),
            visit_code: DEMO_DISKOMINFO_SUBMITTED_CODE,
            tracking_token: Some(DEMO_DISKOMINFO_SUBMITTED_TOKEN),
            visit_kind: VisitKind::Scheduled,
            party_type: PartyType::Individual,
            status: VisitStatus::Submitted,
            visitor_name: "Ahmad Fauzi",
            visitor_origin: "Universitas Padjadjaran",
            visitor_phone: "081344556677",
            visitor_email: Some("ahmad.fauzi@unpad.ac.id"),
            id_doc_type: Some(IdDocType::Ktp),
            id_doc_number: Some("3273021508950002"),
            planned_guest_count: 1,
            actual_guest_count: None,
            purpose_category: "Konsultasi Layanan",
            purpose_detail: "Permohonan koordinasi data terbuka dan API publik.",
            scheduled_start_at: Some(wib_ts(tomorrow, 9, 30)),
            scheduled_end_at: Some(wib_ts(tomorrow, 10, 30)),
            visitor_badge_number: None,
            checked_in_at: None,
            checked_in_by: None,
            checked_out_at: None,
            checked_out_by: None,
            members: vec![],
            event_type: "visit.submitted",
            event_actor_id: None,
            event_note: Some("Menunggu tinjauan Kabid Aptika / TU."),
            notify_user: Some((dki_host_aptika.id, dki_host_aptika.email.as_str(), "visit.submitted")),
        })
        .await?;

        ensure_demo_visit(DemoVisitSpec {
            agency_id: diskominfo.id,
            department_id: dki_umum.id,
            location_id: Some(dki_lobby.id),
            host_user_id: Some(dki_host_sekret.id),
            visit_code: DEMO_DISKOMINFO_RESCHEDULED_CODE,
            tracking_token: Some(DEMO_DISKOMINFO_RESCHEDULED_TOKEN),
            visit_kind: VisitKind::Scheduled,
            party_type: PartyType::Individual,
            status: VisitStatus::Rescheduled,
            visitor_name: "Larasati Putri",
            visitor_origin: "PT Nusantara Digital",
            visitor_phone: "085611223344",
            visitor_email: Some("larasati@nusantaradigital.id"),
            id_doc_type: Some(IdDocType::Sim),
            id_doc_number: Some("9104221108890003"),
            planned_guest_count: 1,
            actual_guest_count: None,
            purpose_category: "Rapat / Audiensi",
            purpose_detail: "Paparan teknis integrasi tanda tangan elektronik.",
            scheduled_start_at: Some(wib_ts(tomorrow, 13, 30)),
            scheduled_end_at: Some(wib_ts(tomorrow, 14, 30)),
            visitor_badge_number: None,
            checked_in_at: None,
            checked_in_by: None,
            checked_out_at: None,
            checked_out_by: None,
            members: vec![],
            event_type: "visit.rescheduled",
            event_actor_id: Some(dki_host_sekret.id),
            event_note: Some("Dialihkan ke sesi siang pukul 13.30 WIB."),
            notify_user: None,
        })
        .await?;

        ensure_demo_visit(DemoVisitSpec {
            agency_id: diskominfo.id,
            department_id: dki_ikp.id,
            location_id: Some(dki_cc.id),
            host_user_id: Some(dki_host_sekret.id),
            visit_code: DEMO_DISKOMINFO_CHECKED_IN_CODE,
            tracking_token: None,
            visit_kind: VisitKind::WalkIn,
            party_type: PartyType::Individual,
            status: VisitStatus::CheckedIn,
            visitor_name: "Bagus Prakoso",
            visitor_origin: "Diskominfo Kota Bandung",
            visitor_phone: "081788990011",
            visitor_email: None,
            id_doc_type: Some(IdDocType::KartuPegawai),
            id_doc_number: Some("199105062018011008"),
            planned_guest_count: 1,
            actual_guest_count: Some(1),
            purpose_category: "Penyerahan Berkas / Surat",
            purpose_detail: "Antar surat undangan rapat koordinasi PPID.",
            scheduled_start_at: Some(recent_checkin),
            scheduled_end_at: None,
            visitor_badge_number: Some("KT-014"),
            checked_in_at: Some(recent_checkin),
            checked_in_by: Some(dki_recep.id),
            checked_out_at: None,
            checked_out_by: None,
            members: vec![],
            event_type: "visit.walk_in_checked_in",
            event_actor_id: Some(dki_recep.id),
            event_note: Some("Tamu langsung terdaftar di Command Center dengan Kartu Tamu KT-014."),
            notify_user: None,
        })
        .await?;

        ensure_demo_visit(DemoVisitSpec {
            agency_id: diskominfo.id,
            department_id: dki_aptika.id,
            location_id: Some(dki_lobby.id),
            host_user_id: Some(dki_host_aptika.id),
            visit_code: "VST-20261210-DKI005",
            tracking_token: None,
            visit_kind: VisitKind::Scheduled,
            party_type: PartyType::Group,
            status: VisitStatus::CheckedOut,
            visitor_name: "Hendra Gunawan",
            visitor_origin: "Inspektorat Daerah",
            visitor_phone: "081122334455",
            visitor_email: Some("hendra.g@inspektorat.local"),
            id_doc_type: Some(IdDocType::Ktp),
            id_doc_number: Some("3273010101850009"),
            planned_guest_count: 4,
            actual_guest_count: Some(4),
            purpose_category: "Pengawasan / Audit",
            purpose_detail: "Evaluasi keamanan informasi sistem pemerintahan.",
            scheduled_start_at: Some(wib_ts(yesterday, 9, 0)),
            scheduled_end_at: Some(wib_ts(yesterday, 11, 0)),
            visitor_badge_number: Some("KT-008"),
            checked_in_at: Some(wib_ts(yesterday, 8, 55)),
            checked_in_by: Some(dki_recep.id),
            checked_out_at: Some(wib_ts(yesterday, 11, 10)),
            checked_out_by: Some(dki_recep.id),
            members: vec![
                VisitMemberSeed {
                    full_name: "Nadia Utami",
                    title_or_role: "Auditor Madya",
                    checked_in: true,
                },
                VisitMemberSeed {
                    full_name: "Bayu Anggara",
                    title_or_role: "Auditor Pertama",
                    checked_in: true,
                },
                VisitMemberSeed {
                    full_name: "Rizky Ramadhan",
                    title_or_role: "Tim Teknis Keamanan",
                    checked_in: true,
                },
            ],
            event_type: "visit.checked_out",
            event_actor_id: Some(dki_recep.id),
            event_note: Some("Kunjungan audit selesai dan Kartu Tamu KT-008 dikembalikan."),
            notify_user: None,
        })
        .await?;

        ensure_demo_visit(DemoVisitSpec {
            agency_id: diskominfo.id,
            department_id: dki_ikp.id,
            location_id: Some(dki_lobby.id),
            host_user_id: Some(dki_host_sekret.id),
            visit_code: "VST-20261210-DKI006",
            tracking_token: None,
            visit_kind: VisitKind::WalkIn,
            party_type: PartyType::Individual,
            status: VisitStatus::AutoClosedUnreported,
            visitor_name: "Dian Permana",
            visitor_origin: "Media Radar Daerah",
            visitor_phone: "082133445566",
            visitor_email: None,
            id_doc_type: Some(IdDocType::Ktp),
            id_doc_number: Some("3273052004920007"),
            planned_guest_count: 1,
            actual_guest_count: Some(1),
            purpose_category: "Peliputan / Informasi Publik",
            purpose_detail: "Konfirmasi jadwal konferensi pers layanan publik.",
            scheduled_start_at: Some(wib_ts(yesterday, 14, 0)),
            scheduled_end_at: None,
            visitor_badge_number: Some("KT-021"),
            checked_in_at: Some(wib_ts(yesterday, 14, 0)),
            checked_in_by: Some(dki_recep.id),
            checked_out_at: None,
            checked_out_by: None,
            members: vec![],
            event_type: "visit.auto_closed_unreported",
            event_actor_id: None,
            event_note: Some("Ditutup otomatis EOD karena melewati jam operasional (+60 menit)."),
            notify_user: None,
        })
        .await?;

        ensure_demo_visit(DemoVisitSpec {
            agency_id: diskominfo.id,
            department_id: dki_aptika.id,
            location_id: Some(dki_lobby.id),
            host_user_id: Some(dki_host_aptika.id),
            visit_code: "VST-20261210-DKI007",
            tracking_token: None,
            visit_kind: VisitKind::Scheduled,
            party_type: PartyType::Individual,
            status: VisitStatus::Rejected,
            visitor_name: "Rudi Hartono",
            visitor_origin: "Vendor Swasta Mandiri",
            visitor_phone: "081900112233",
            visitor_email: Some("rudi@vendor.example.com"),
            id_doc_type: Some(IdDocType::Ktp),
            id_doc_number: Some("3273091103880005"),
            planned_guest_count: 1,
            actual_guest_count: None,
            purpose_category: "Lainnya",
            purpose_detail: "Penawaran produk tanpa surat tugas maupun jadwal pengadaan.",
            scheduled_start_at: Some(wib_ts(yesterday, 11, 0)),
            scheduled_end_at: Some(wib_ts(yesterday, 12, 0)),
            visitor_badge_number: None,
            checked_in_at: None,
            checked_in_by: None,
            checked_out_at: None,
            checked_out_by: None,
            members: vec![],
            event_type: "visit.rejected",
            event_actor_id: Some(dki_host_aptika.id),
            event_note: Some("Ditolak: harap ajukan melalui katalog resmi pengadaan instansi."),
            notify_user: None,
        })
        .await?;

        // BAPPEDA demo visits
        ensure_demo_visit(DemoVisitSpec {
            agency_id: bappeda.id,
            department_id: bpd_perencanaan.id,
            location_id: Some(bpd_lobby.id),
            host_user_id: Some(bpd_host.id),
            visit_code: DEMO_BAPPEDA_SUBMITTED_CODE,
            tracking_token: Some(DEMO_BAPPEDA_SUBMITTED_TOKEN),
            visit_kind: VisitKind::Scheduled,
            party_type: PartyType::Individual,
            status: VisitStatus::Submitted,
            visitor_name: "Mega Safitri",
            visitor_origin: "Bappeda Provinsi",
            visitor_phone: "081277665544",
            visitor_email: Some("mega.safitri@bappedaprov.go.id"),
            id_doc_type: Some(IdDocType::Ktp),
            id_doc_number: Some("3273071907930006"),
            planned_guest_count: 1,
            actual_guest_count: None,
            purpose_category: "Koordinasi",
            purpose_detail: "Sinkronisasi indikator RKPD tahun anggaran berikutnya.",
            scheduled_start_at: Some(wib_ts(tomorrow, 10, 0)),
            scheduled_end_at: Some(wib_ts(tomorrow, 11, 30)),
            visitor_badge_number: None,
            checked_in_at: None,
            checked_in_by: None,
            checked_out_at: None,
            checked_out_by: None,
            members: vec![],
            event_type: "visit.submitted",
            event_actor_id: None,
            event_note: Some("Menunggu persetujuan Kabid Perencanaan & Evaluasi."),
            notify_user: Some((bpd_host.id, bpd_host.email.as_str(), "visit.submitted")),
        })
        .await?;

        ensure_demo_visit(DemoVisitSpec {
            agency_id: bappeda.id,
            department_id: bpd_perencanaan.id,
            location_id: Some(bpd_lobby.id),
            host_user_id: Some(bpd_host.id),
            visit_code: DEMO_BAPPEDA_APPROVED_CODE,
            tracking_token: Some(DEMO_BAPPEDA_APPROVED_TOKEN),
            visit_kind: VisitKind::Scheduled,
            party_type: PartyType::Group,
            status: VisitStatus::Approved,
            visitor_name: "Yusuf Maulana",
            visitor_origin: "Badan Pusat Statistik Daerah",
            visitor_phone: "081355443322",
            visitor_email: Some("yusuf.maulana@bps.go.id"),
            id_doc_type: Some(IdDocType::KartuPegawai),
            id_doc_number: Some("198808142012121001"),
            planned_guest_count: 3,
            actual_guest_count: None,
            purpose_category: "Rapat / Audiensi",
            purpose_detail: "Rekonsiliasi data statistik sektoral daerah.",
            scheduled_start_at: Some(wib_ts(today, 11, 0)),
            scheduled_end_at: Some(wib_ts(today, 12, 30)),
            visitor_badge_number: None,
            checked_in_at: None,
            checked_in_by: None,
            checked_out_at: None,
            checked_out_by: None,
            members: vec![
                VisitMemberSeed {
                    full_name: "Putri Maharani",
                    title_or_role: "Statistisi Ahli Pertama",
                    checked_in: false,
                },
                VisitMemberSeed {
                    full_name: "Ilham Pratama",
                    title_or_role: "Koordinator Data Sektoral",
                    checked_in: false,
                },
            ],
            event_type: "visit.approved",
            event_actor_id: Some(bpd_host.id),
            event_note: Some("Disetujui, ruang rapat lantai 2 siap digunakan."),
            notify_user: None,
        })
        .await?;

        ensure_demo_visit(DemoVisitSpec {
            agency_id: bappeda.id,
            department_id: bpd_sekret.id,
            location_id: Some(bpd_lobby.id),
            host_user_id: Some(bpd_host.id),
            visit_code: "VST-20261210-BPD003",
            tracking_token: None,
            visit_kind: VisitKind::WalkIn,
            party_type: PartyType::Individual,
            status: VisitStatus::CheckedOut,
            visitor_name: "Citra Dewi",
            visitor_origin: "Dinas PUPR",
            visitor_phone: "085299887766",
            visitor_email: None,
            id_doc_type: Some(IdDocType::Sim),
            id_doc_number: Some("9308112204940002"),
            planned_guest_count: 1,
            actual_guest_count: Some(1),
            purpose_category: "Penyerahan Berkas / Surat",
            purpose_detail: "Penyampaian dokumen usulan program infrastruktur.",
            scheduled_start_at: Some(wib_ts(yesterday, 9, 30)),
            scheduled_end_at: None,
            visitor_badge_number: None,
            checked_in_at: Some(wib_ts(yesterday, 9, 30)),
            checked_in_by: Some(bpd_recep.id),
            checked_out_at: Some(wib_ts(yesterday, 10, 45)),
            checked_out_by: Some(bpd_recep.id),
            members: vec![],
            event_type: "visit.checked_out",
            event_actor_id: Some(bpd_recep.id),
            event_note: Some("Berkas diterima Sekretariat Bappeda."),
            notify_user: None,
        })
        .await?;

        ensure_demo_survey(
            "VST-20261210-DKI005",
            IkmScores {
                u1_persyaratan: 4,
                u2_prosedur: 4,
                u3_waktu: 4,
                u4_biaya: 4,
                u5_produk: 4,
                u6_kompetensi: 4,
                u7_perilaku: 4,
                u8_pengaduan: 3,
                u9_sarana: 4,
            },
            "Proses penerimaan tamu sangat tertib dan ruang tunggu nyaman.",
            SurveyChannel::WebTracking,
        )
        .await?;

        ensure_demo_survey(
            "VST-20261210-BPD003",
            IkmScores {
                u1_persyaratan: 4,
                u2_prosedur: 3,
                u3_waktu: 4,
                u4_biaya: 4,
                u5_produk: 3,
                u6_kompetensi: 4,
                u7_perilaku: 4,
                u8_pengaduan: 3,
                u9_sarana: 3,
            },
            "Petugas lobi ramah dan alur penyerahan berkas cepat.",
            SurveyChannel::Kiosk,
        )
        .await?;

        let dki_room_aptika = ensure_meeting_room(
            &diskominfo,
            &dki_lobby,
            "RR-APTIKA-01",
            "Ruang Rapat Aptika Lt. 2",
            "Lantai 2",
            16,
            &["Videotron", "Audio Konferensi", "Wi-Fi Khusus"],
            false,
        )
        .await?;
        let dki_room_vip = ensure_meeting_room(
            &diskominfo,
            &dki_lobby,
            "RR-VIP-KADIS",
            "Ruang Jamuan Pimpinan (VIP)",
            "Lantai 1 Sayap Timur",
            8,
            &["Sofa Protokol", "Layar Presentasi", "Akses Lobi Khusus"],
            true,
        )
        .await?;

        let bpd_room_utama = ensure_meeting_room(
            &bappeda,
            &bpd_lobby,
            "RR-BPD-01",
            "Aula Rapat Utama Bappeda",
            "Lantai 2",
            30,
            &["Proyektor Dual", "Pengeras Suara", "Meja Bundar"],
            false,
        )
        .await?;

        ensure_demo_visit_room_and_vip(
            DEMO_DISKOMINFO_APPROVED_CODE,
            &dki_room_aptika,
            false,
            None,
            None,
            None,
            None,
        )
        .await?;

        ensure_demo_visit_room_and_vip(
            DEMO_BAPPEDA_APPROVED_CODE,
            &bpd_room_utama,
            true,
            Some(VipTier::VipPimpinan),
            Some(bpd_host.id),
            Some("VIP-01 Depan Lobi"),
            Some("Penyambutan protokol oleh Kasubbag Umum & TU serta pengawalan parkir depan lobi."),
        )
        .await?;

        let _ = dki_room_vip;

        Ok::<_, laravel::Error>(())
    })
    .await
}
