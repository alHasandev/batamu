mod inspire;
mod maintenance;
mod storage;

pub use maintenance::{
    ANONYMIZED_MEMBER_NAME, ANONYMIZED_VISITOR_NAME, AnonymizePiiReport, AutoCloseReport, ExpireVisitsReport,
    anonymize_expired_pii, auto_close_eod, expire_visits,
};

use laravel::schedule::{self, Schedule};

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("inspire").hourly();

    schedule
        .call(run_auto_close_eod)
        .name("visits-auto-close-eod")
        .every_fifteen_minutes()
        .without_overlapping()
        .on_one_runner();

    schedule
        .call(run_expire_visits)
        .name("visits-expire-daily")
        .hourly()
        .without_overlapping()
        .on_one_runner();

    // Daily at 18:00 UTC (01:00 WIB)
    schedule
        .call(run_anonymize_expired_pii)
        .name("visits-anonymize-expired-pii")
        .daily_at("18:00")
        .without_overlapping()
        .on_one_runner();
}

async fn run_auto_close_eod() -> laravel::Result<()> {
    let report = auto_close_eod().await?;
    tracing::info!(
        checked = report.checked_count,
        closed = report.closed_count,
        "Scheduler auto_close_eod selesai"
    );
    Ok(())
}

async fn run_expire_visits() -> laravel::Result<()> {
    let report = expire_visits().await?;
    tracing::info!(
        checked = report.checked_count,
        expired = report.expired_count,
        "Scheduler expire_visits selesai"
    );
    Ok(())
}

async fn run_anonymize_expired_pii() -> laravel::Result<()> {
    let report = anonymize_expired_pii().await?;
    tracing::info!(
        checked = report.checked_count,
        anonymized = report.anonymized_count,
        deleted_objects = report.deleted_objects_count,
        "Scheduler anonymize_expired_pii selesai"
    );
    Ok(())
}
