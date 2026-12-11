use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        r#"
        ALTER TABLE users
            ADD COLUMN sso_provider TEXT,
            ADD COLUMN sso_subject TEXT,
            ADD COLUMN sso_linked_at TIMESTAMPTZ;

        CREATE UNIQUE INDEX idx_users_sso_provider_subject
            ON users (sso_provider, sso_subject)
            WHERE sso_subject IS NOT NULL;

        CREATE INDEX idx_users_nip
            ON users (nip)
            WHERE nip IS NOT NULL;
        "#,
    )
    .unprepared()
    .await?;

    Ok(())
}
