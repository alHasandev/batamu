use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        r#"
        CREATE TABLE visit_surveys (
            id UUID PRIMARY KEY,
            agency_id UUID NOT NULL REFERENCES agencies(id) ON DELETE RESTRICT,
            department_id UUID NOT NULL REFERENCES departments(id) ON DELETE RESTRICT,
            visit_id UUID NOT NULL UNIQUE REFERENCES visits(id) ON DELETE CASCADE,
            u1_persyaratan SMALLINT NOT NULL CHECK (u1_persyaratan BETWEEN 1 AND 4),
            u2_prosedur SMALLINT NOT NULL CHECK (u2_prosedur BETWEEN 1 AND 4),
            u3_waktu SMALLINT NOT NULL CHECK (u3_waktu BETWEEN 1 AND 4),
            u4_biaya SMALLINT NOT NULL CHECK (u4_biaya BETWEEN 1 AND 4),
            u5_produk SMALLINT NOT NULL CHECK (u5_produk BETWEEN 1 AND 4),
            u6_kompetensi SMALLINT NOT NULL CHECK (u6_kompetensi BETWEEN 1 AND 4),
            u7_perilaku SMALLINT NOT NULL CHECK (u7_perilaku BETWEEN 1 AND 4),
            u8_pengaduan SMALLINT NOT NULL CHECK (u8_pengaduan BETWEEN 1 AND 4),
            u9_sarana SMALLINT NOT NULL CHECK (u9_sarana BETWEEN 1 AND 4),
            nrr_score DOUBLE PRECISION NOT NULL,
            ikm_value DOUBLE PRECISION NOT NULL,
            service_grade TEXT NOT NULL CHECK (service_grade IN ('A', 'B', 'C', 'D')),
            feedback_comment TEXT,
            submitted_channel TEXT NOT NULL DEFAULT 'web_tracking' CHECK (
                submitted_channel IN ('web_tracking', 'kiosk')
            ),
            submitted_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        );

        CREATE INDEX idx_visit_surveys_agency_submitted
            ON visit_surveys (agency_id, submitted_at DESC);
        CREATE INDEX idx_visit_surveys_agency_department
            ON visit_surveys (agency_id, department_id);
        "#,
    )
    .unprepared()
    .await?;

    Ok(())
}
