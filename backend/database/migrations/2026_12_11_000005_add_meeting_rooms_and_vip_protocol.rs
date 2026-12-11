use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        r#"
        CREATE TABLE meeting_rooms (
            id UUID PRIMARY KEY,
            agency_id UUID NOT NULL REFERENCES agencies(id) ON DELETE RESTRICT,
            location_id UUID NOT NULL REFERENCES locations(id) ON DELETE RESTRICT,
            name TEXT NOT NULL,
            code TEXT NOT NULL,
            floor_label TEXT,
            capacity INTEGER NOT NULL DEFAULT 10 CHECK (capacity >= 1),
            facilities_json JSONB NOT NULL DEFAULT '[]'::jsonb,
            is_vip_only BOOLEAN NOT NULL DEFAULT FALSE,
            is_active BOOLEAN NOT NULL DEFAULT TRUE,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            UNIQUE (agency_id, code)
        );

        CREATE INDEX idx_meeting_rooms_agency_location
            ON meeting_rooms (agency_id, location_id, is_active);

        ALTER TABLE visits
            ADD COLUMN meeting_room_id UUID REFERENCES meeting_rooms(id) ON DELETE SET NULL,
            ADD COLUMN is_vip BOOLEAN NOT NULL DEFAULT FALSE,
            ADD COLUMN vip_tier TEXT CHECK (
                vip_tier IS NULL OR vip_tier IN ('vvip', 'vip_pimpinan', 'vip_tamu_negara', 'vip_mitra')
            ),
            ADD COLUMN protocol_officer_user_id UUID REFERENCES users(id) ON DELETE SET NULL,
            ADD COLUMN protocol_notes TEXT,
            ADD COLUMN parking_slot TEXT,
            ADD COLUMN vip_priority_notified_at TIMESTAMPTZ;

        CREATE INDEX idx_visits_agency_room_schedule
            ON visits (agency_id, meeting_room_id, scheduled_start_at, scheduled_end_at);
        CREATE INDEX idx_visits_agency_vip_status
            ON visits (agency_id, is_vip, status, created_at DESC);
        "#,
    )
    .unprepared()
    .await?;

    Ok(())
}
