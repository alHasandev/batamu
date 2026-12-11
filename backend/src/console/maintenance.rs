use std::collections::HashMap;

use laravel::console::{Console, command};
use laravel::db;
use laravel::model::update;
use laravel::str::Uuid;
use laravel::time::{Dates, ToSpan};
use serde_json::json;

use crate::actions::audit::{AuditEntry, record_audit_log};
use crate::actions::visits::record_visit_event;
use crate::domain::schedule::{eod_auto_close_cutoff, is_visit_date_expired};
use crate::domain::visit_state::{self, VisitTransition};
use crate::models::{Agency, IdDocType, Visit, VisitMember, VisitStatus};
use crate::services::storage;

pub const ANONYMIZED_VISITOR_NAME: &str = "Tamu Teranonimkan";
pub const ANONYMIZED_MEMBER_NAME: &str = "Anggota Teranonimkan";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AutoCloseReport {
    pub checked_count: usize,
    pub closed_count: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ExpireVisitsReport {
    pub checked_count: usize,
    pub expired_count: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AnonymizePiiReport {
    pub checked_count: usize,
    pub anonymized_count: usize,
    pub deleted_objects_count: usize,
}

pub async fn auto_close_eod() -> laravel::Result<AutoCloseReport> {
    let now = laravel::now().timestamp();
    let agencies: HashMap<Uuid, Agency> = Agency::all()
        .await?
        .into_iter()
        .map(|agency| (agency.id, agency))
        .collect();

    let mut report = AutoCloseReport::default();
    let mut last_id: Option<Uuid> = None;

    loop {
        let mut query = Visit::query().filter(Visit::status.eq(VisitStatus::CheckedIn));
        if let Some(cursor) = last_id {
            query = query.filter(Visit::id.gt(cursor));
        }
        let visits = query.order_by(Visit::id.asc()).limit(200).get().await?;
        if visits.is_empty() {
            break;
        }
        last_id = visits.last().map(|v| v.id);

        for mut visit in visits {
            report.checked_count += 1;
            let Some(agency) = agencies.get(&visit.agency_id) else {
                continue;
            };

            let ref_ts = visit
                .checked_in_at
                .or(visit.scheduled_start_at)
                .unwrap_or(visit.created_at);
            let cutoff = eod_auto_close_cutoff(&agency.operating_hours_json, ref_ts);

            if now < cutoff {
                continue;
            }

            let Ok(next_status) = visit_state::transition(visit.status, VisitTransition::AutoCloseEod) else {
                continue;
            };

            db::transaction(async |_| {
                update!(visit { status: next_status }).await?;

                record_visit_event(
                    visit.id,
                    visit.agency_id,
                    "visit.auto_closed_unreported",
                    None,
                    Some(
                        "Ditutup otomatis oleh sistem karena melewati batas jam operasional lobi (+60 menit)."
                            .to_owned(),
                    ),
                    json!({
                        "checked_in_at": ref_ts,
                        "cutoff_at": cutoff,
                        "auto_closed_at": now,
                    }),
                )
                .await?;

                record_audit_log(AuditEntry {
                    agency_id: Some(visit.agency_id),
                    actor_user_id: None,
                    action: "visit.auto_closed_eod".to_owned(),
                    target_type: "visit".to_owned(),
                    target_id: Some(visit.id),
                    metadata_json: json!({
                        "visit_code": visit.visit_code,
                        "cutoff_at": cutoff,
                    }),
                    ip_address: None,
                    user_agent: Some("scheduler/auto_close_eod".to_owned()),
                })
                .await?;

                Ok::<_, laravel::Error>(())
            })
            .await?;

            report.closed_count += 1;
        }
    }

    Ok(report)
}

pub async fn expire_visits() -> laravel::Result<ExpireVisitsReport> {
    let now = laravel::now().timestamp();
    let agencies: HashMap<Uuid, Agency> = Agency::all()
        .await?
        .into_iter()
        .map(|agency| (agency.id, agency))
        .collect();

    let mut report = ExpireVisitsReport::default();
    let mut last_id: Option<Uuid> = None;

    loop {
        let mut query = Visit::query().filter(Visit::status.is_in([VisitStatus::Submitted, VisitStatus::Approved]));
        if let Some(cursor) = last_id {
            query = query.filter(Visit::id.gt(cursor));
        }
        let visits = query.order_by(Visit::id.asc()).limit(200).get().await?;
        if visits.is_empty() {
            break;
        }
        last_id = visits.last().map(|v| v.id);

        for mut visit in visits {
            report.checked_count += 1;
            let Some(agency) = agencies.get(&visit.agency_id) else {
                continue;
            };

            if !is_visit_date_expired(
                &agency.operating_hours_json,
                visit.scheduled_end_at,
                visit.scheduled_start_at,
                visit.created_at,
                now,
            ) {
                continue;
            }

            let previous_status = visit.status;
            let Ok(next_status) = visit_state::transition(previous_status, VisitTransition::Expire) else {
                continue;
            };

            db::transaction(async |_| {
                update!(visit { status: next_status }).await?;

                record_visit_event(
                    visit.id,
                    visit.agency_id,
                    "visit.expired",
                    None,
                    Some("Permohonan atau tiket kunjungan kedaluwarsa karena melewati tanggal kunjungan.".to_owned()),
                    json!({
                        "previous_status": previous_status,
                        "expired_at": now,
                    }),
                )
                .await?;

                record_audit_log(AuditEntry {
                    agency_id: Some(visit.agency_id),
                    actor_user_id: None,
                    action: "visit.expired".to_owned(),
                    target_type: "visit".to_owned(),
                    target_id: Some(visit.id),
                    metadata_json: json!({
                        "visit_code": visit.visit_code,
                        "previous_status": previous_status,
                    }),
                    ip_address: None,
                    user_agent: Some("scheduler/expire_visits".to_owned()),
                })
                .await?;

                Ok::<_, laravel::Error>(())
            })
            .await?;

            report.expired_count += 1;
        }
    }

    Ok(report)
}

pub async fn anonymize_expired_pii() -> laravel::Result<AnonymizePiiReport> {
    let now_zoned = laravel::now();
    let now_ts = now_zoned.timestamp();
    let agencies = Agency::all().await?;

    let mut report = AnonymizePiiReport::default();

    for agency in agencies {
        let retention_days = i64::from(agency.pii_retention_days.max(1));
        let cutoff = now_zoned.minus(retention_days.days()).timestamp();

        let mut last_id: Option<Uuid> = None;

        loop {
            let mut query = Visit::query()
                .filter(Visit::agency_id.eq(agency.id) & Visit::anonymized_at.is_null() & Visit::created_at.lt(cutoff));
            if let Some(cursor) = last_id {
                query = query.filter(Visit::id.gt(cursor));
            }
            let visits = query.order_by(Visit::id.asc()).limit(200).get().await?;
            if visits.is_empty() {
                break;
            }
            last_id = visits.last().map(|v| v.id);

            for mut visit in visits {
                report.checked_count += 1;

                let had_photo = visit.photo_object_key.as_deref().is_some_and(|k| !k.trim().is_empty());
                let had_letter = visit.letter_object_key.as_deref().is_some_and(|k| !k.trim().is_empty());

                if had_photo {
                    storage::delete_if_present(visit.photo_object_key.as_deref()).await?;
                    report.deleted_objects_count += 1;
                }
                if had_letter {
                    storage::delete_if_present(visit.letter_object_key.as_deref()).await?;
                    report.deleted_objects_count += 1;
                }

                let visit_id_text = visit.id.to_string();
                let agency_id = visit.agency_id;

                db::transaction(async |_| {
                    update!(visit {
                        tracking_token_hash: None::<String>,
                        visitor_name: ANONYMIZED_VISITOR_NAME.to_owned(),
                        visitor_phone_enc: None::<Vec<u8>>,
                        visitor_phone_masked: None::<String>,
                        visitor_email: None::<String>,
                        id_doc_type: None::<IdDocType>,
                        id_doc_number_enc: None::<Vec<u8>>,
                        id_doc_number_masked: None::<String>,
                        photo_object_key: None::<String>,
                        letter_object_key: None::<String>,
                        anonymized_at: Some(now_ts),
                    })
                    .await?;

                    let mut members = VisitMember::query()
                        .filter(VisitMember::visit_id.eq(visit.id) & VisitMember::agency_id.eq(agency_id))
                        .get()
                        .await?;
                    for member in &mut members {
                        update!(member {
                            full_name: ANONYMIZED_MEMBER_NAME.to_owned(),
                            title_or_role: None::<String>,
                            anonymized_at: Some(now_ts),
                        })
                        .await?;
                    }

                    db::query!(
                        "UPDATE notifications
                         SET recipient = CASE WHEN user_id IS NULL THEN '[teranonimkan]' ELSE recipient END,
                             payload_json = CASE
                                 WHEN jsonb_exists(payload_json, 'visitor_name')
                                     THEN jsonb_set(payload_json, ARRAY['visitor_name'], to_jsonb('Tamu Teranonimkan'::text))
                                 ELSE payload_json
                             END
                         WHERE agency_id = {agency_id} AND payload_json->>'visit_id' = {visit_id_text}"
                    )
                    .update()
                    .await?;

                    record_visit_event(
                        visit.id,
                        agency_id,
                        "visit.pii_anonymized",
                        None,
                        Some("Data PII kunjungan dianonimkan otomatis sesuai masa retensi UU PDP.".to_owned()),
                        json!({
                            "retention_days": agency.pii_retention_days,
                            "deleted_photo": had_photo,
                            "deleted_letter": had_letter,
                        }),
                    )
                    .await?;

                    record_audit_log(AuditEntry {
                        agency_id: Some(agency_id),
                        actor_user_id: None,
                        action: "visit.pii_anonymized".to_owned(),
                        target_type: "visit".to_owned(),
                        target_id: Some(visit.id),
                        metadata_json: json!({
                            "visit_code": visit.visit_code,
                            "retention_days": agency.pii_retention_days,
                            "deleted_photo": had_photo,
                            "deleted_letter": had_letter,
                        }),
                        ip_address: None,
                        user_agent: Some("scheduler/anonymize_expired_pii".to_owned()),
                    })
                    .await?;

                    Ok::<_, laravel::Error>(())
                })
                .await?;

                report.anonymized_count += 1;
            }
        }
    }

    Ok(report)
}

/// Auto-close checked-in visits that passed agency closing time + 60 minutes.
#[command("visits:auto-close-eod")]
async fn auto_close_eod_command(console: &mut Console) -> laravel::Result<()> {
    let report = auto_close_eod().await?;
    console.info(format!(
        "auto_close_eod selesai: {} diperiksa, {} ditutup (auto_closed_unreported).",
        report.checked_count, report.closed_count
    ));
    Ok(())
}

/// Expire submitted/approved visits whose scheduled date has passed.
#[command("visits:expire")]
async fn expire_visits_command(console: &mut Console) -> laravel::Result<()> {
    let report = expire_visits().await?;
    console.info(format!(
        "expire_visits selesai: {} diperiksa, {} kedaluwarsa (expired).",
        report.checked_count, report.expired_count
    ));
    Ok(())
}

/// Anonymize PII and delete S3 objects past each agency's pii_retention_days.
#[command("visits:anonymize-pii")]
async fn anonymize_expired_pii_command(console: &mut Console) -> laravel::Result<()> {
    let report = anonymize_expired_pii().await?;
    console.info(format!(
        "anonymize_expired_pii selesai: {} diperiksa, {} dianonimkan, {} objek S3 dihapus.",
        report.checked_count, report.anonymized_count, report.deleted_objects_count
    ));
    Ok(())
}
