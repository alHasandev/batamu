use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        r#"
        UPDATE visits SET status = 'rescheduled' WHERE status = 'reschedule_proposed';
        ALTER TABLE visits DROP CONSTRAINT IF EXISTS visits_status_check;
        ALTER TABLE visits ADD CONSTRAINT visits_status_check CHECK (
            status IN (
                'submitted',
                'approved',
                'rejected',
                'rescheduled',
                'checked_in',
                'checked_out',
                'auto_closed_unreported',
                'cancelled',
                'expired'
            )
        );
        "#,
    )
    .unprepared()
    .await?;

    Ok(())
}
