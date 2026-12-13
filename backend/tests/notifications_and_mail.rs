use std::sync::{Arc, Mutex};

use app::config::mail::SmtpSettings;
use app::jobs::DeliverNotificationEmail;
use app::mail::VisitNotificationMail;
use app::models::{
    Agency, Department, Location, Notification, NotificationChannel, NotificationStatus, User, Visit, VisitStatus,
};
use app::services::smtp_mail::SmtpTransport;
use app::services::whatsapp::{WhatsAppDriver, WhatsAppMessage};
use laravel::mail::{Message, Transport};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::{mail, queue, storage};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

async fn spawn_mock_smtp_server(fail_on_data: bool) -> (u16, Arc<Mutex<Vec<String>>>, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind smtp port");
    let port = listener.local_addr().expect("local addr").port();
    let transcripts = Arc::new(Mutex::new(Vec::new()));
    let captured = Arc::clone(&transcripts);

    let handle = tokio::spawn(async move {
        let Ok((socket, _)) = listener.accept().await else {
            return;
        };
        let (read_half, mut write_half) = socket.into_split();
        let mut reader = BufReader::new(read_half);
        let mut line = String::new();

        let _ = write_half.write_all(b"220 mock-smtp.local ESMTP ready\r\n").await;
        let _ = write_half.flush().await;

        let mut in_data = false;
        let mut body_buf = String::new();

        loop {
            line.clear();
            match reader.read_line(&mut line).await {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }

            if in_data {
                if line == ".\r\n" || line == ".\n" {
                    captured.lock().unwrap().push(body_buf.clone());
                    let resp = if fail_on_data {
                        b"550 5.1.1 Mailbox unavailable\r\n".as_slice()
                    } else {
                        b"250 2.0.0 Queued\r\n".as_slice()
                    };
                    let _ = write_half.write_all(resp).await;
                    let _ = write_half.flush().await;
                    in_data = false;
                    continue;
                }
                body_buf.push_str(&line);
                continue;
            }

            let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
            captured.lock().unwrap().push(trimmed.to_owned());
            let upper = trimmed.to_ascii_uppercase();

            if upper.starts_with("EHLO") || upper.starts_with("HELO") {
                let _ = write_half
                    .write_all(b"250-mock-smtp.local\r\n250 SIZE 10485760\r\n")
                    .await;
            } else if upper.starts_with("MAIL FROM:") || upper.starts_with("RCPT TO:") {
                let _ = write_half.write_all(b"250 2.1.0 Ok\r\n").await;
            } else if upper == "DATA" {
                in_data = true;
                let _ = write_half.write_all(b"354 End data with <CR><LF>.<CR><LF>\r\n").await;
            } else if upper == "QUIT" {
                let _ = write_half.write_all(b"221 2.0.0 Bye\r\n").await;
                let _ = write_half.flush().await;
                break;
            } else {
                let _ = write_half.write_all(b"250 Ok\r\n").await;
            }
            let _ = write_half.flush().await;
        }
    });

    (port, transcripts, handle)
}

#[laravel::test]
async fn visit_lifecycle_queues_email_jobs_and_sends_visit_notification_mails(app: Application) -> laravel::Result<()> {
    let _s3 = storage::fake("s3")?;

    let agency = create!(Agency::factory() {
        slug: "bappeda-mail",
        name: "Bappeda Kota Contoh",
        short_name: "BAPPEDA",
    })
    .await?;
    let dept = Department::factory().for_agency(&agency).create().await?;
    let location = Location::factory().for_agency(&agency).create().await?;

    let host = create!(User::factory().approver_host(&agency) {
        email: "host.bappeda@contoh.go.id",
        full_name: "Kepala Bidang Perencanaan",
    })
    .await?;
    let receptionist = create!(User::factory().receptionist(&agency) {
        email: "resepsionis.bappeda@contoh.go.id",
    })
    .await?;

    // Phase 1: with queue::fake(), verify jobs are queued across public submit + host approval
    {
        let queue = queue::fake();

        let submit_res = app
            .post("/api/v1/public/agencies/bappeda-mail/visits")
            .json(json!({
                "department_id": dept.id,
                "host_user_id": host.id,
                "party_type": "individual",
                "visitor_name": "Andi Pengunjung",
                "visitor_phone": "081234560001",
                "visitor_email": "andi.tamu@example.com",
                "planned_guest_count": 1,
                "purpose_category": "Konsultasi",
                "scheduled_start_at": "2026-12-16T02:00:00Z",
                "scheduled_end_at": "2026-12-16T03:00:00Z",
                "privacy_consent_accepted": true
            }))
            .await;
        submit_res.assert_created();

        let created: serde_json::Value = submit_res.json();
        let visit_id: laravel::str::Uuid = created["visit"]["id"].as_str().unwrap().parse()?;

        queue.assert_pushed_times::<DeliverNotificationEmail>(1);
        queue.assert_pushed_where::<DeliverNotificationEmail>(|job| job.subject.contains("Pengajuan Kunjungan"));

        let host_in_app = Notification::query()
            .filter(
                Notification::user_id.eq(Some(host.id))
                    & Notification::channel.eq(NotificationChannel::InApp)
                    & Notification::template.eq("visit.submitted"),
            )
            .count()
            .await?;
        assert_eq!(host_in_app, 1);

        app.post(format!("/api/v1/agency/visits/{visit_id}/approve"))
            .acting_as(&host)
            .json(json!({}))
            .await
            .assert_ok();

        queue.assert_pushed_times::<DeliverNotificationEmail>(2);
        queue.assert_pushed_where::<DeliverNotificationEmail>(|job| job.subject.contains("Disetujui"));
    }

    // Phase 2: without queue::fake() and with mail::fake(), sync queue runs DeliverNotificationEmail
    let mail = mail::fake();

    let submit_res = app
        .post("/api/v1/public/agencies/bappeda-mail/visits")
        .json(json!({
            "department_id": dept.id,
            "host_user_id": host.id,
            "party_type": "individual",
            "visitor_name": "Citra Tamu",
            "visitor_phone": "081234560002",
            "visitor_email": "citra.tamu@example.com",
            "planned_guest_count": 1,
            "purpose_category": "Koordinasi",
            "scheduled_start_at": "2026-12-16T04:00:00Z",
            "scheduled_end_at": "2026-12-16T05:00:00Z",
            "privacy_consent_accepted": true
        }))
        .await;
    submit_res.assert_created();
    let created: serde_json::Value = submit_res.json();
    let visit_id: laravel::str::Uuid = created["visit"]["id"].as_str().unwrap().parse()?;
    let visit_code = created["visit"]["visit_code"].as_str().unwrap().to_owned();

    mail.assert_sent_where::<VisitNotificationMail>(|sent| {
        sent.has_to("citra.tamu@example.com") && sent.html().is_some_and(|h| h.contains(&visit_code))
    });

    // Walk-in arrival notifies host via both Email and InApp
    let _ = visit_id;
    app.post("/api/v1/agency/visits/walk-in")
        .acting_as(&receptionist)
        .json(json!({
            "department_id": dept.id,
            "location_id": location.id,
            "host_user_id": host.id,
            "party_type": "individual",
            "visitor_name": "Dodi Walkin",
            "visitor_phone": "081234560003",
            "visitor_email": "dodi.walkin@example.com",
            "planned_guest_count": 1,
            "purpose_category": "Pelayanan",
            "visitor_badge_number": "KT-101",
            "privacy_consent_accepted": true
        }))
        .await
        .assert_created();

    mail.assert_sent_where::<VisitNotificationMail>(|sent| {
        sent.has_to("host.bappeda@contoh.go.id")
            && sent.subject().contains("Tamu Langsung Hadir")
            && sent.text().is_some_and(|t| t.contains("Dodi Walkin"))
    });

    let sent_count = Notification::query()
        .filter(
            Notification::agency_id.eq(agency.id)
                & Notification::channel.eq(NotificationChannel::Email)
                & Notification::status.eq(NotificationStatus::Sent),
        )
        .count()
        .await?;
    assert!(sent_count >= 2);

    Ok(())
}

#[laravel::test]
async fn deliver_notification_email_job_and_smtp_transport_handle_success_and_failure(
    app: Application,
) -> laravel::Result<()> {
    let agency = Agency::factory().create().await?;

    let mut notif_ok = create!(Notification {
        agency_id: agency.id,
        user_id: None::<laravel::str::Uuid>,
        channel: NotificationChannel::Email,
        recipient: "tamu.smtp@example.com",
        template: "visit_approved",
        payload_json: json!({ "visit_code": "BJM-2026120604" }),
        status: NotificationStatus::Pending,
    })
    .await?;

    {
        let mail = mail::fake();

        app.job(DeliverNotificationEmail {
            notification_id: notif_ok.id,
            subject: "Tiket Kunjungan Disetujui".to_owned(),
            html_body: "<p>Tiket BJM-2026120604 disetujui.</p>".to_owned(),
            text_body: "Tiket BJM-2026120604 disetujui.".to_owned(),
        })
        .await
        .assert_succeeded();

        mail.assert_sent_where::<VisitNotificationMail>(|sent| {
            sent.has_to("tamu.smtp@example.com") && sent.subject() == "Tiket Kunjungan Disetujui"
        });
    }

    notif_ok = Notification::find_or_fail(notif_ok.id).await?;
    assert_eq!(notif_ok.status, NotificationStatus::Sent);
    assert!(notif_ok.sent_at.is_some());
    assert!(notif_ok.last_error.is_none());

    // Invalid recipient triggers handle() failure + records last_error, and failed() marks NotificationStatus::Failed
    let mut notif_fail = create!(Notification {
        agency_id: agency.id,
        user_id: None::<laravel::str::Uuid>,
        channel: NotificationChannel::Email,
        recipient: "alamat-tidak-valid",
        template: "visit_rejected",
        payload_json: json!({}),
        status: NotificationStatus::Pending,
    })
    .await?;

    let unused_listener = TcpListener::bind("127.0.0.1:0").await?;
    let dead_port = unused_listener.local_addr()?.port();
    drop(unused_listener);

    let failing_settings = SmtpSettings {
        host: "127.0.0.1".to_owned(),
        port: dead_port,
        username: None,
        password: None,
        encryption: "none".to_owned(),
    };
    let failing_transport = SmtpTransport::from_settings(&failing_settings)?;
    let test_email = mail::render(
        Message::new()
            .from("noreply@portal-tamu.local")
            .to("tamu.gagal@example.com")
            .subject("Uji Gagal")
            .html("<p>Test</p>")
            .text("Test"),
    )?;
    let send_err = failing_transport.send(&test_email).await;
    assert!(send_err.is_err());

    // Direct SMTP transport success roundtrip against local async mock SMTP server
    let (mock_port, transcript, server_task) = spawn_mock_smtp_server(false).await;
    let ok_settings = SmtpSettings {
        host: "127.0.0.1".to_owned(),
        port: mock_port,
        username: None,
        password: None,
        encryption: "none".to_owned(),
    };
    let ok_transport = SmtpTransport::from_settings(&ok_settings)?;
    let smtp_email = mail::render(
        Message::new()
            .from("portal-tamu@contoh.go.id")
            .to("penerima.smtp@example.com")
            .subject("Notifikasi SMTP Portal Tamu")
            .html("<p>Konten HTML Portal Tamu</p>")
            .text("Konten teks Portal Tamu"),
    )?;
    ok_transport.send(&smtp_email).await?;
    drop(ok_transport);
    let _ = server_task.await;

    let transcript_joined = transcript.lock().unwrap().join("\n");
    assert!(transcript_joined.contains("MAIL FROM:<portal-tamu@contoh.go.id>"));
    assert!(transcript_joined.contains("RCPT TO:<penerima.smtp@example.com>"));
    assert!(transcript_joined.contains("Notifikasi SMTP Portal Tamu"));
    assert!(transcript_joined.contains("Konten HTML Portal Tamu"));

    // Simulate job failure marking Failed when mail sending fails (missing notification returns Ok early, whereas bad recipient / transport error sets Failed)
    let (err_port, _err_tx, err_task) = spawn_mock_smtp_server(true).await;
    let reject_transport = SmtpTransport::from_settings(&SmtpSettings {
        host: "127.0.0.1".to_owned(),
        port: err_port,
        username: None,
        password: None,
        encryption: "none".to_owned(),
    })?;
    assert!(reject_transport.send(&smtp_email).await.is_err());
    drop(reject_transport);
    let _ = err_task.await;

    let fail_job = DeliverNotificationEmail {
        notification_id: notif_fail.id,
        subject: "Subject".to_owned(),
        html_body: "<p>Body</p>".to_owned(),
        text_body: "Body".to_owned(),
    };
    app.job(fail_job.clone()).await.assert_failed();
    notif_fail = Notification::find_or_fail(notif_fail.id).await?;
    assert_eq!(notif_fail.status, NotificationStatus::Pending);
    assert!(notif_fail.last_error.is_some());

    fail_job
        .failed(&laravel::Error::new(502, std::io::Error::other("SMTP permanen gagal")))
        .await?;
    notif_fail = Notification::find_or_fail(notif_fail.id).await?;
    assert_eq!(notif_fail.status, NotificationStatus::Failed);
    assert!(
        notif_fail
            .last_error
            .as_deref()
            .is_some_and(|e| e.contains("SMTP permanen gagal"))
    );

    Ok(())
}

#[laravel::test]
async fn in_app_notifications_endpoints_enforce_rbac_isolation_and_mark_read(app: Application) -> laravel::Result<()> {
    app.get("/api/v1/notifications").await.assert_unauthorized();

    let agency_a = Agency::factory().create().await?;
    let dept_a = Department::factory().for_agency(&agency_a).create().await?;
    let visit_a = Visit::factory()
        .for_agency_department(&agency_a, &dept_a)
        .status(VisitStatus::Submitted)
        .create()
        .await?;

    let agency_b = Agency::factory().create().await?;

    let host_a = User::factory().approver_host(&agency_a).create().await?;
    let admin_a = User::factory().agency_admin(&agency_a).create().await?;
    let host_b = User::factory().approver_host(&agency_b).create().await?;
    let super_admin = User::factory().super_admin().create().await?;
    let parent_exec = User::factory().parent_executive().create().await?;

    app.get("/api/v1/notifications")
        .acting_as(&super_admin)
        .await
        .assert_forbidden();
    app.get("/api/v1/notifications")
        .acting_as(&parent_exec)
        .await
        .assert_forbidden();

    let unread_host_a = create!(Notification {
        agency_id: agency_a.id,
        user_id: Some(host_a.id),
        channel: NotificationChannel::InApp,
        recipient: host_a.id.to_string(),
        template: "visit_submitted_host",
        payload_json: json!({
            "visit_id": visit_a.id,
            "visit_code": visit_a.visit_code,
            "message": "Permohonan kunjungan baru menunggu persetujuan."
        }),
        status: NotificationStatus::Sent,
    })
    .await?;

    let read_host_a = create!(Notification {
        agency_id: agency_a.id,
        user_id: Some(host_a.id),
        channel: NotificationChannel::InApp,
        recipient: host_a.id.to_string(),
        template: "visit_walk_in_host",
        payload_json: json!({ "visit_id": visit_a.id }),
        status: NotificationStatus::Sent,
        read_at: Some(laravel::now().timestamp()),
    })
    .await?;

    let _email_row_ignored = create!(Notification {
        agency_id: agency_a.id,
        user_id: Some(host_a.id),
        channel: NotificationChannel::Email,
        recipient: host_a.email.clone(),
        template: "visit_submitted_host",
        payload_json: json!({}),
        status: NotificationStatus::Sent,
    })
    .await?;

    let admin_a_notif = create!(Notification {
        agency_id: agency_a.id,
        user_id: Some(admin_a.id),
        channel: NotificationChannel::InApp,
        recipient: admin_a.id.to_string(),
        template: "visit_submitted_host",
        payload_json: json!({}),
        status: NotificationStatus::Sent,
    })
    .await?;

    let host_b_notif = create!(Notification {
        agency_id: agency_b.id,
        user_id: Some(host_b.id),
        channel: NotificationChannel::InApp,
        recipient: host_b.id.to_string(),
        template: "visit_submitted_host",
        payload_json: json!({}),
        status: NotificationStatus::Sent,
    })
    .await?;

    // List only own in_app notifications
    app.get("/api/v1/notifications")
        .acting_as(&host_a)
        .await
        .assert_ok()
        .assert_json_count_at("data", 2)
        .assert_json_path("unread_count", 1);

    app.get("/api/v1/notifications?unread_only=true")
        .acting_as(&host_a)
        .await
        .assert_ok()
        .assert_json_count_at("data", 1)
        .assert_json_path("data.0.id", unread_host_a.id.to_string())
        .assert_json_path("unread_count", 1);

    // Same-OPD another user's notification -> 403; cross-OPD notification -> 404
    app.post(format!("/api/v1/notifications/{}/read", admin_a_notif.id))
        .acting_as(&host_a)
        .await
        .assert_forbidden();

    app.post(format!("/api/v1/notifications/{}/read", host_b_notif.id))
        .acting_as(&host_a)
        .await
        .assert_not_found();

    // Mark unread notification read + idempotency check
    app.post(format!("/api/v1/notifications/{}/read", unread_host_a.id))
        .acting_as(&host_a)
        .await
        .assert_ok()
        .assert_json_path("unread_count", 0);

    let updated = Notification::find_or_fail(unread_host_a.id).await?;
    assert!(updated.read_at.is_some());

    let _ = read_host_a;
    app.post(format!("/api/v1/notifications/{}/read", unread_host_a.id))
        .acting_as(&host_a)
        .await
        .assert_ok()
        .assert_json_path("unread_count", 0);

    Ok(())
}

#[laravel::test]
async fn whatsapp_driver_stub_resolves_and_defers_delivery(app: Application) -> laravel::Result<()> {
    let driver = app.resolve::<dyn WhatsAppDriver>().await;

    assert_eq!(driver.driver_name(), "stub");
    assert!(!driver.is_enabled());

    let result = driver
        .send(&WhatsAppMessage {
            to_phone: "081234567890".to_owned(),
            template: "visit_approved".to_owned(),
            body: "Tiket kunjungan Anda telah disetujui.".to_owned(),
            metadata: json!({ "visit_code": "BJM-2026120605" }),
        })
        .await?;

    assert!(!result.delivered);
    assert_eq!(result.driver, "stub");
    assert!(result.external_id.is_none());

    Ok(())
}
