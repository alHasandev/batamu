use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        r#"
        LOCK TABLE visits IN SHARE ROW EXCLUSIVE MODE;
        ALTER TABLE visits DROP CONSTRAINT visits_code_format;
        UPDATE visits SET visit_code = 'BJM-' || right(visit_code, 10);

        UPDATE notifications
        SET payload_json = jsonb_set(payload_json, '{visit_code}',
            to_jsonb('BJM-' || right(payload_json->>'visit_code', 10)))
        WHERE payload_json->>'visit_code' ~ '^VST-[0-9]{10}$';

        ALTER TABLE visits ADD CONSTRAINT visits_code_format CHECK (
            visit_code ~ '^BJM-[0-9]{4}(0[1-9]|1[0-2])[0-9]{4}$' AND right(visit_code,4) <> '0000'
        );

        -- The upsert serializes allocations for one month across all agencies.
        CREATE OR REPLACE FUNCTION next_visit_code(ym text) RETURNS text LANGUAGE plpgsql AS $$
        DECLARE n integer; candidate text;
        BEGIN
            LOOP
                INSERT INTO visit_code_counters AS c VALUES (ym, 1)
                ON CONFLICT (period) DO UPDATE SET last_number = c.last_number + 1
                    WHERE c.last_number < 9999
                RETURNING last_number INTO n;
                IF NOT FOUND THEN RETURN NULL; END IF;
                candidate := 'BJM-' || ym || lpad(n::text,4,'0');
                IF NOT EXISTS (SELECT FROM visits WHERE visit_code = candidate) THEN RETURN candidate; END IF;
            END LOOP;
        END $$;
        "#,
    )
    .unprepared()
    .await?;
    Ok(())
}
