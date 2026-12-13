use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        r#"
        LOCK TABLE visits IN SHARE ROW EXCLUSIVE MODE;
        CREATE TABLE visit_code_counters (
            period TEXT PRIMARY KEY,
            last_number INTEGER NOT NULL CHECK (last_number BETWEEN 1 AND 9999)
        );

        -- Reserve preferred numbers first, then fill gaps in creation order.
        CREATE TEMP TABLE code_map ON COMMIT DROP AS
        SELECT id, created_at, visit_code AS old_code,
            CASE WHEN visit_code ~ '^VST-[0-9]{4}(0[1-9]|1[0-2])[0-9]{2}-'
                THEN substring(visit_code, 5, 6)
                ELSE to_char(created_at AT TIME ZONE 'Asia/Makassar', 'YYYYMM') END AS period,
            CASE WHEN visit_code ~ '^VST-2026121[01]-DKI00[1-7]$' THEN right(visit_code,1)::int
                 WHEN visit_code ~ '^VST-2026121[01]-BPD00[1-3]$' THEN 7 + right(visit_code,1)::int
                 WHEN visit_code ~ '-[0-9]{6}$' THEN nullif(right(visit_code,4)::int,0)
            END AS preferred,
            NULL::text AS new_code
        FROM visits WHERE visit_code !~ '^VST-[0-9]{4}(0[1-9]|1[0-2])[0-9]{4}$';

        DO $$
        DECLARE rec record; candidate text; n int; prev_period text;
        BEGIN
            FOR rec IN SELECT * FROM code_map ORDER BY period,
                (old_code ~ '-(DKI|BPD)00[1-7]$') DESC, preferred IS NULL, created_at, id
            LOOP
                IF prev_period IS DISTINCT FROM rec.period THEN
                    n := 0;
                    prev_period := rec.period;
                END IF;
                candidate := 'VST-' || rec.period || lpad(rec.preferred::text, 4, '0');
                IF candidate IS NULL OR EXISTS (SELECT FROM visits WHERE visit_code = candidate) THEN
                    LOOP
                        n := n + 1;
                        IF n > 9999 THEN RAISE EXCEPTION 'Kode kunjungan penuh untuk %', rec.period; END IF;
                        candidate := 'VST-' || rec.period || lpad(n::text,4,'0');
                        EXIT WHEN NOT EXISTS (SELECT FROM visits WHERE visit_code = candidate);
                    END LOOP;
                END IF;
                UPDATE visits SET visit_code = candidate WHERE id = rec.id;
                UPDATE code_map SET new_code = candidate WHERE id = rec.id;
            END LOOP;
        END $$;

        UPDATE notifications n SET payload_json = jsonb_set(n.payload_json, '{visit_code}', to_jsonb(m.new_code))
        FROM code_map m WHERE n.payload_json->>'visit_code' = m.old_code;

        ALTER TABLE visits ADD CONSTRAINT visits_code_format CHECK (
            visit_code ~ '^VST-[0-9]{4}(0[1-9]|1[0-2])[0-9]{4}$' AND right(visit_code,4) <> '0000'
        );

        -- The upsert serializes allocations for one month across all agencies.
        CREATE FUNCTION next_visit_code(ym text) RETURNS text LANGUAGE plpgsql AS $$
        DECLARE n integer; candidate text;
        BEGIN
            LOOP
                INSERT INTO visit_code_counters AS c VALUES (ym, 1)
                ON CONFLICT (period) DO UPDATE SET last_number = c.last_number + 1
                    WHERE c.last_number < 9999
                RETURNING last_number INTO n;
                IF NOT FOUND THEN RETURN NULL; END IF;
                candidate := 'VST-' || ym || lpad(n::text,4,'0');
                IF NOT EXISTS (SELECT FROM visits WHERE visit_code = candidate) THEN RETURN candidate; END IF;
            END LOOP;
        END $$;
        "#,
    )
    .unprepared()
    .await?;
    Ok(())
}
