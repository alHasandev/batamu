use laravel::model::create;
use laravel::str::Uuid;
use laravel::time::{Dates, Timestamp};
use serde_json::json;

use crate::domain::schedule::resolve_timezone;
use crate::jobs::DeliverNotificationEmail;
use crate::mail::visit_notification::render_visit_email_bodies;
use crate::models::{Agency, Notification, NotificationChannel, NotificationStatus, User, UserRole, Visit};

pub async fn dispatch_email_jobs(jobs: Vec<DeliverNotificationEmail>) -> laravel::Result<()> {
    for job in jobs {
        job.dispatch().await?;
    }
    Ok(())
}

fn format_window(agency: &Agency, start: Option<Timestamp>, end: Option<Timestamp>) -> String {
    let tz = resolve_timezone(&agency.operating_hours_json);
    match (start, end) {
        (Some(s), Some(e)) => {
            let s_local = s.in_tz(&tz).unwrap_or_else(|_| s.in_tz("UTC").expect("UTC valid"));
            let e_local = e.in_tz(&tz).unwrap_or_else(|_| e.in_tz("UTC").expect("UTC valid"));
            if s_local.date() == e_local.date() {
                format!(
                    "{} pukul {} - {} ({tz})",
                    s_local.format("%d-%m-%Y"),
                    s_local.format("%H:%M"),
                    e_local.format("%H:%M")
                )
            } else {
                format!(
                    "{} s.d. {} ({tz})",
                    s_local.format("%d-%m-%Y %H:%M"),
                    e_local.format("%d-%m-%Y %H:%M")
                )
            }
        }
        (Some(s), None) => {
            let s_local = s.in_tz(&tz).unwrap_or_else(|_| s.in_tz("UTC").expect("UTC valid"));
            format!("{} ({tz})", s_local.format("%d-%m-%Y %H:%M"))
        }
        _ => "Sesuai jadwal lobi".to_owned(),
    }
}

async fn resolve_agency_recipients(visit: &Visit, exclude_user_id: Option<Uuid>) -> laravel::Result<Vec<User>> {
    let users = if let Some(host_id) = visit.host_user_id {
        User::query()
            .filter(User::id.eq(host_id) & User::agency_id.eq(Some(visit.agency_id)) & User::is_active.eq(true))
            .get()
            .await?
    } else {
        User::query()
            .filter(
                User::agency_id.eq(Some(visit.agency_id))
                    & User::department_id.eq(Some(visit.department_id))
                    & User::is_active.eq(true)
                    & User::role.eq(UserRole::ApproverHost),
            )
            .get()
            .await?
    };

    Ok(users.into_iter().filter(|u| Some(u.id) != exclude_user_id).collect())
}

#[allow(clippy::too_many_arguments)]
async fn create_in_app_notifications(
    recipients: &[User],
    agency_id: Uuid,
    template: &str,
    payload: serde_json::Value,
) -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    for recipient in recipients {
        create!(Notification {
            agency_id,
            user_id: Some(recipient.id),
            channel: NotificationChannel::InApp,
            recipient: recipient.email.clone(),
            template: template.to_owned(),
            payload_json: payload.clone(),
            status: NotificationStatus::Sent,
            read_at: None::<Timestamp>,
            sent_at: Some(now),
            last_error: None::<String>,
        })
        .await?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn prepare_email_job(
    agency_id: Uuid,
    user_id: Option<Uuid>,
    recipient_email: &str,
    template: &str,
    payload: serde_json::Value,
    subject: String,
    html_body: String,
    text_body: String,
) -> laravel::Result<DeliverNotificationEmail> {
    let notification = create!(Notification {
        agency_id,
        user_id,
        channel: NotificationChannel::Email,
        recipient: recipient_email.trim().to_lowercase(),
        template: template.to_owned(),
        payload_json: payload,
        status: NotificationStatus::Pending,
        read_at: None::<Timestamp>,
        sent_at: None::<Timestamp>,
        last_error: None::<String>,
    })
    .await?;

    Ok(DeliverNotificationEmail {
        notification_id: notification.id,
        subject,
        html_body,
        text_body,
    })
}

fn base_visit_payload(visit: &Visit) -> serde_json::Value {
    json!({
        "visit_id": visit.id,
        "visit_code": visit.visit_code,
        "visitor_name": visit.visitor_name,
        "visitor_origin": visit.visitor_origin,
        "party_type": visit.party_type,
        "status": visit.status,
        "department_id": visit.department_id,
        "location_id": visit.location_id,
    })
}

fn absolute_app_url(path: &str) -> String {
    let config = laravel::config();
    let base = config.app.url.trim_end_matches('/');
    format!("{base}{path}")
}

pub async fn notify_visit_submitted(
    visit: &Visit,
    agency: &Agency,
    tracking_url: &str,
) -> laravel::Result<Vec<DeliverNotificationEmail>> {
    let recipients = resolve_agency_recipients(visit, None).await?;
    let mut payload = base_visit_payload(visit);
    payload["planned_guest_count"] = json!(visit.planned_guest_count);

    create_in_app_notifications(&recipients, visit.agency_id, "visit.submitted", payload.clone()).await?;

    let mut email_jobs = Vec::new();
    if let Some(ref visitor_email) = visit.visitor_email {
        let window = format_window(agency, visit.scheduled_start_at, visit.scheduled_end_at);
        let full_tracking_url = absolute_app_url(tracking_url);
        let subject = format!(
            "[{}] Pengajuan Kunjungan {} Diterima",
            agency.short_name, visit.visit_code
        );
        let (html_body, text_body) = render_visit_email_bodies(
            &agency.name,
            "Permohonan Kunjungan Diterima",
            "Permohonan kunjungan Anda telah tercatat dan sedang menunggu peninjauan oleh Unit Kerja / Tuan Rumah terkait.",
            &[
                ("Kode Kunjungan", &visit.visit_code),
                ("OPD Tujuan", &agency.name),
                ("Nama Pemohon", &visit.visitor_name),
                ("Jadwal Usulan", &window),
                ("Keperluan", &visit.purpose_category),
            ],
            Some(("Lacak Status Kunjungan", &full_tracking_url)),
            "Simpan tautan pelacakan di atas karena bersifat rahasia dan tidak dapat dipulihkan secara otomatis.",
        );

        let mut visitor_payload = payload;
        visitor_payload["audience"] = json!("visitor");
        email_jobs.push(
            prepare_email_job(
                visit.agency_id,
                None,
                visitor_email,
                "visit.submitted",
                visitor_payload,
                subject,
                html_body,
                text_body,
            )
            .await?,
        );
    }

    Ok(email_jobs)
}

pub async fn notify_visit_approved(
    visit: &Visit,
    agency: &Agency,
    actor_user_id: Uuid,
) -> laravel::Result<Vec<DeliverNotificationEmail>> {
    let recipients = resolve_agency_recipients(visit, Some(actor_user_id)).await?;
    let payload = base_visit_payload(visit);
    create_in_app_notifications(&recipients, visit.agency_id, "visit.approved", payload.clone()).await?;

    let mut email_jobs = Vec::new();
    if let Some(ref visitor_email) = visit.visitor_email {
        let window = format_window(agency, visit.scheduled_start_at, visit.scheduled_end_at);
        let track_path = absolute_app_url(&format!("/lacak/{}", visit.visit_code));
        let subject = format!("[{}] Kunjungan {} Disetujui", agency.short_name, visit.visit_code);
        let (html_body, text_body) = render_visit_email_bodies(
            &agency.name,
            "Permohonan Kunjungan Disetujui",
            "Permohonan kunjungan Anda telah disetujui. Silakan tunjukkan Kode Kunjungan atau Tiket QR dari tautan pelacakan Anda saat tiba di lobi.",
            &[
                ("Kode Kunjungan", &visit.visit_code),
                ("OPD Tujuan", &agency.name),
                ("Nama Tamu", &visit.visitor_name),
                ("Jadwal Kunjungan", &window),
                ("Portal Pelacakan", &track_path),
            ],
            None,
            "Gunakan tautan pelacakan ber-token yang Anda terima saat pengajuan untuk menampilkan atau mencetak Tiket Kunjungan QR.",
        );

        email_jobs.push(
            prepare_email_job(
                visit.agency_id,
                None,
                visitor_email,
                "visit.approved",
                payload,
                subject,
                html_body,
                text_body,
            )
            .await?,
        );
    }

    Ok(email_jobs)
}

pub async fn notify_visit_rejected(
    visit: &Visit,
    agency: &Agency,
    reason: &str,
) -> laravel::Result<Vec<DeliverNotificationEmail>> {
    let mut email_jobs = Vec::new();
    if let Some(ref visitor_email) = visit.visitor_email {
        let mut payload = base_visit_payload(visit);
        payload["reason"] = json!(reason);

        let subject = format!("[{}] Kunjungan {} Ditolak", agency.short_name, visit.visit_code);
        let (html_body, text_body) = render_visit_email_bodies(
            &agency.name,
            "Permohonan Kunjungan Belum Dapat Disetujui",
            "Mohon maaf, permohonan kunjungan Anda belum dapat disetujui oleh instansi terkait.",
            &[
                ("Kode Kunjungan", &visit.visit_code),
                ("OPD Tujuan", &agency.name),
                ("Nama Tamu", &visit.visitor_name),
                ("Alasan", reason),
            ],
            None,
            "Anda dapat mengajukan permohonan kunjungan baru pada waktu lain sesuai ketersediaan layanan OPD.",
        );

        email_jobs.push(
            prepare_email_job(
                visit.agency_id,
                None,
                visitor_email,
                "visit.rejected",
                payload,
                subject,
                html_body,
                text_body,
            )
            .await?,
        );
    }
    Ok(email_jobs)
}

pub async fn notify_visit_rescheduled(
    visit: &Visit,
    agency: &Agency,
    reason: Option<&str>,
) -> laravel::Result<Vec<DeliverNotificationEmail>> {
    let mut email_jobs = Vec::new();
    if let Some(ref visitor_email) = visit.visitor_email {
        let window = format_window(agency, visit.scheduled_start_at, visit.scheduled_end_at);
        let reason_text = reason.unwrap_or("Penyesuaian agenda Tuan Rumah / Unit Kerja.");
        let mut payload = base_visit_payload(visit);
        payload["reason"] = json!(reason_text);

        let subject = format!(
            "[{}] Usulan Jadwal Ulang Kunjungan {}",
            agency.short_name, visit.visit_code
        );
        let (html_body, text_body) = render_visit_email_bodies(
            &agency.name,
            "Usulan Jadwal Ulang Kunjungan",
            "Instansi mengajukan penjadwalan ulang untuk permohonan kunjungan Anda. Silakan buka tautan pelacakan Anda untuk mengonfirmasi atau membatalkan jadwal baru.",
            &[
                ("Kode Kunjungan", &visit.visit_code),
                ("OPD Tujuan", &agency.name),
                ("Jadwal Baru", &window),
                ("Catatan", reason_text),
            ],
            None,
            "Buka tautan pelacakan ber-token yang Anda terima saat pendaftaran untuk memberikan konfirmasi.",
        );

        email_jobs.push(
            prepare_email_job(
                visit.agency_id,
                None,
                visitor_email,
                "visit.rescheduled",
                payload,
                subject,
                html_body,
                text_body,
            )
            .await?,
        );
    }
    Ok(email_jobs)
}

pub async fn notify_visit_reschedule_confirmed(
    visit: &Visit,
    agency: &Agency,
) -> laravel::Result<Vec<DeliverNotificationEmail>> {
    let recipients = resolve_agency_recipients(visit, None).await?;
    let payload = base_visit_payload(visit);
    create_in_app_notifications(
        &recipients,
        visit.agency_id,
        "visit.reschedule_confirmed",
        payload.clone(),
    )
    .await?;

    let mut email_jobs = Vec::new();
    if let Some(ref visitor_email) = visit.visitor_email {
        let window = format_window(agency, visit.scheduled_start_at, visit.scheduled_end_at);
        let subject = format!(
            "[{}] Konfirmasi Jadwal Kunjungan {} Disetujui",
            agency.short_name, visit.visit_code
        );
        let (html_body, text_body) = render_visit_email_bodies(
            &agency.name,
            "Jadwal Ulang Dikonfirmasi",
            "Terima kasih telah mengonfirmasi jadwal ulang. Tiket Kunjungan QR Anda kini aktif.",
            &[
                ("Kode Kunjungan", &visit.visit_code),
                ("OPD Tujuan", &agency.name),
                ("Jadwal Terkonfirmasi", &window),
            ],
            None,
            "Tunjukkan Kode Kunjungan atau Tiket QR saat melapor di lobi OPD.",
        );

        email_jobs.push(
            prepare_email_job(
                visit.agency_id,
                None,
                visitor_email,
                "visit.reschedule_confirmed",
                payload,
                subject,
                html_body,
                text_body,
            )
            .await?,
        );
    }

    Ok(email_jobs)
}

pub async fn notify_visit_cancelled(
    visit: &Visit,
    agency: &Agency,
    reason: Option<&str>,
) -> laravel::Result<Vec<DeliverNotificationEmail>> {
    let recipients = resolve_agency_recipients(visit, None).await?;
    let mut payload = base_visit_payload(visit);
    if let Some(r) = reason {
        payload["reason"] = json!(r);
    }
    create_in_app_notifications(&recipients, visit.agency_id, "visit.cancelled", payload.clone()).await?;

    let mut email_jobs = Vec::new();
    if let Some(ref visitor_email) = visit.visitor_email {
        let subject = format!("[{}] Kunjungan {} Dibatalkan", agency.short_name, visit.visit_code);
        let (html_body, text_body) = render_visit_email_bodies(
            &agency.name,
            "Kunjungan Dibatalkan",
            "Permohonan kunjungan Anda telah dibatalkan sesuai permintaan Anda.",
            &[
                ("Kode Kunjungan", &visit.visit_code),
                ("OPD Tujuan", &agency.name),
                ("Catatan", reason.unwrap_or("Dibatalkan oleh pemohon.")),
            ],
            None,
            "Anda dapat membuat pengajuan baru kapan saja melalui Portal Tamu Digital.",
        );

        email_jobs.push(
            prepare_email_job(
                visit.agency_id,
                None,
                visitor_email,
                "visit.cancelled",
                payload,
                subject,
                html_body,
                text_body,
            )
            .await?,
        );
    }

    Ok(email_jobs)
}

pub async fn notify_visit_delegated(visit: &Visit, actor_user_id: Uuid) -> laravel::Result<()> {
    let recipients = resolve_agency_recipients(visit, Some(actor_user_id)).await?;
    let payload = base_visit_payload(visit);
    create_in_app_notifications(&recipients, visit.agency_id, "visit.delegated", payload).await
}

pub async fn notify_walk_in_arrived(visit: &Visit, agency: &Agency) -> laravel::Result<Vec<DeliverNotificationEmail>> {
    let recipients = resolve_agency_recipients(visit, None).await?;
    let mut payload = base_visit_payload(visit);
    payload["actual_guest_count"] = json!(visit.actual_guest_count);

    create_in_app_notifications(&recipients, visit.agency_id, "visit.walk_in_arrived", payload.clone()).await?;

    let mut email_jobs = Vec::new();
    for recipient in recipients {
        let guest_count = visit
            .actual_guest_count
            .unwrap_or(visit.planned_guest_count)
            .to_string();
        let origin = visit.visitor_origin.as_deref().unwrap_or("-");
        let subject = format!(
            "[{}] Tamu Langsung Hadir di Lobi ({})",
            agency.short_name, visit.visit_code
        );
        let (html_body, text_body) = render_visit_email_bodies(
            &agency.name,
            "Pemberitahuan Kehadiran Tamu Langsung (Walk-in)",
            "Tamu langsung telah check-in di lobi dan menunggu konfirmasi penerimaan Anda.",
            &[
                ("Kode Kunjungan", &visit.visit_code),
                ("Nama Tamu", &visit.visitor_name),
                ("Asal Instansi", origin),
                ("Jumlah Tamu", &guest_count),
                ("Keperluan", &visit.purpose_category),
            ],
            None,
            "Silakan buka Portal Tamu Digital untuk melihat detail kunjungan.",
        );

        email_jobs.push(
            prepare_email_job(
                visit.agency_id,
                Some(recipient.id),
                &recipient.email,
                "visit.walk_in_arrived",
                payload.clone(),
                subject,
                html_body,
                text_body,
            )
            .await?,
        );
    }

    Ok(email_jobs)
}

pub async fn notify_vip_protocol_alert(
    visit: &Visit,
    agency: &Agency,
    room_name: Option<&str>,
    actor_user_id: Option<Uuid>,
) -> laravel::Result<Vec<DeliverNotificationEmail>> {
    let mut recipients = User::query()
        .filter(
            User::agency_id.eq(Some(visit.agency_id))
                & User::is_active.eq(true)
                & User::role.is_in([UserRole::Receptionist, UserRole::AgencyAdmin]),
        )
        .get()
        .await?;

    for extra_id in [visit.protocol_officer_user_id, visit.host_user_id]
        .into_iter()
        .flatten()
    {
        if !recipients.iter().any(|u| u.id == extra_id)
            && let Some(u) = User::query()
                .filter(User::id.eq(extra_id) & User::agency_id.eq(Some(visit.agency_id)) & User::is_active.eq(true))
                .first()
                .await?
        {
            recipients.push(u);
        }
    }

    if let Some(actor_id) = actor_user_id {
        // Keep protocol officer and receptionists even if actor also holds one of those roles;
        // only exclude the actor if they aren't the designated protocol officer or receptionist.
        recipients.retain(|u| {
            u.id != actor_id || Some(u.id) == visit.protocol_officer_user_id || u.role == UserRole::Receptionist
        });
    }

    let mut payload = base_visit_payload(visit);
    payload["is_vip"] = json!(true);
    payload["vip_tier"] = json!(visit.vip_tier);
    payload["meeting_room_id"] = json!(visit.meeting_room_id);
    payload["meeting_room_name"] = json!(room_name);
    payload["parking_slot"] = json!(visit.parking_slot);
    payload["protocol_notes"] = json!(visit.protocol_notes);

    create_in_app_notifications(&recipients, visit.agency_id, "visit.vip_alert", payload.clone()).await?;

    let window = format_window(agency, visit.scheduled_start_at, visit.scheduled_end_at);
    let tier_label = match visit.vip_tier {
        Some(crate::models::VipTier::Vvip) => "VVIP",
        Some(crate::models::VipTier::VipPimpinan) => "VIP Pimpinan",
        Some(crate::models::VipTier::VipTamuNegara) => "VIP Tamu Negara / Resmi",
        Some(crate::models::VipTier::VipMitra) => "VIP Mitra Strategis",
        None => "VIP",
    };

    let mut email_jobs = Vec::new();
    for recipient in recipients {
        let subject = format!(
            "[PRIORITAS {tier_label}] {} — {} ({})",
            agency.short_name, visit.visitor_name, visit.visit_code
        );
        let (html_body, text_body) = render_visit_email_bodies(
            &agency.name,
            "Pemberitahuan Protokol Tamu VIP",
            "Terdapat kunjungan berstatus VIP yang memerlukan kesiapan penyambutan, pengamanan, dan ruang rapat.",
            &[
                ("Kode Kunjungan", &visit.visit_code),
                ("Kategori VIP", tier_label),
                ("Nama Tamu VIP", &visit.visitor_name),
                ("Asal Instansi", visit.visitor_origin.as_deref().unwrap_or("-")),
                ("Jadwal", &window),
                ("Ruang Rapat", room_name.unwrap_or("Belum ditetapkan")),
                ("Slot Parkir", visit.parking_slot.as_deref().unwrap_or("-")),
                ("Catatan Protokol", visit.protocol_notes.as_deref().unwrap_or("-")),
            ],
            None,
            "Mohon koordinasikan kesiapan lobi, parkir, dan ruangan sesuai protokol instansi.",
        );

        email_jobs.push(
            prepare_email_job(
                visit.agency_id,
                Some(recipient.id),
                &recipient.email,
                "visit.vip_alert",
                payload.clone(),
                subject,
                html_body,
                text_body,
            )
            .await?,
        );
    }

    Ok(email_jobs)
}
