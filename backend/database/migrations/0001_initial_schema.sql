-- Initial PostgreSQL schema for Portal Tamu Digital Multi-OPD (Milestone 1).
-- All operational tenant tables embed `agency_id` and composite `(agency_id, ...)` indexes
-- to guarantee strict multi-OPD isolation per ADR-0001 and UU PDP compliance per ADR-0003.

CREATE TABLE agencies (
    id UUID PRIMARY KEY,
    slug TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    short_name TEXT NOT NULL,
    logo_object_key TEXT,
    letterhead_json JSONB NOT NULL DEFAULT '{}'::jsonb,
    operating_hours_json JSONB NOT NULL DEFAULT '{}'::jsonb,
    require_letter_for_group BOOLEAN NOT NULL DEFAULT TRUE,
    use_visitor_badge BOOLEAN NOT NULL DEFAULT TRUE,
    pii_retention_days INTEGER NOT NULL DEFAULT 365 CHECK (pii_retention_days >= 1),
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_agencies_active_slug ON agencies (is_active, slug);

CREATE TABLE departments (
    id UUID PRIMARY KEY,
    agency_id UUID NOT NULL REFERENCES agencies(id) ON DELETE RESTRICT,
    parent_id UUID REFERENCES departments(id) ON DELETE SET NULL,
    name TEXT NOT NULL,
    code TEXT NOT NULL,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (agency_id, code)
);

CREATE INDEX idx_departments_agency_active ON departments (agency_id, is_active, name);
CREATE INDEX idx_departments_agency_parent ON departments (agency_id, parent_id);

CREATE TABLE locations (
    id UUID PRIMARY KEY,
    agency_id UUID NOT NULL REFERENCES agencies(id) ON DELETE RESTRICT,
    name TEXT NOT NULL,
    address TEXT,
    kiosk_pin_hash TEXT,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (agency_id, name)
);

CREATE INDEX idx_locations_agency_active ON locations (agency_id, is_active);

CREATE TABLE users (
    id UUID PRIMARY KEY,
    agency_id UUID REFERENCES agencies(id) ON DELETE RESTRICT,
    department_id UUID REFERENCES departments(id) ON DELETE SET NULL,
    role TEXT NOT NULL CHECK (
        role IN ('super_admin', 'agency_admin', 'approver_host', 'receptionist', 'executive')
    ),
    nip TEXT,
    email TEXT NOT NULL UNIQUE,
    full_name TEXT NOT NULL,
    job_title TEXT,
    password_hash TEXT NOT NULL,
    remember_token VARCHAR(100),
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT chk_users_role_agency_scope CHECK (
        (role = 'super_admin' AND agency_id IS NULL)
        OR (role IN ('agency_admin', 'approver_host', 'receptionist') AND agency_id IS NOT NULL)
        OR (role = 'executive')
    )
);

CREATE INDEX idx_users_agency_role_active ON users (agency_id, role, is_active);
CREATE INDEX idx_users_agency_department ON users (agency_id, department_id);

CREATE TABLE visits (
    id UUID PRIMARY KEY,
    agency_id UUID NOT NULL REFERENCES agencies(id) ON DELETE RESTRICT,
    department_id UUID NOT NULL REFERENCES departments(id) ON DELETE RESTRICT,
    location_id UUID REFERENCES locations(id) ON DELETE SET NULL,
    host_user_id UUID REFERENCES users(id) ON DELETE SET NULL,
    visit_code TEXT NOT NULL UNIQUE,
    tracking_token_hash TEXT,
    visit_kind TEXT NOT NULL CHECK (visit_kind IN ('scheduled', 'walk_in')),
    party_type TEXT NOT NULL CHECK (party_type IN ('individual', 'group')),
    status TEXT NOT NULL CHECK (
        status IN (
            'submitted',
            'approved',
            'rejected',
            'reschedule_proposed',
            'rescheduled',
            'checked_in',
            'checked_out',
            'cancelled',
            'expired'
        )
    ),
    visitor_name TEXT NOT NULL,
    visitor_origin TEXT,
    visitor_phone_enc BYTEA,
    visitor_phone_masked TEXT,
    visitor_email TEXT,
    id_doc_type TEXT CHECK (
        id_doc_type IS NULL
        OR id_doc_type IN ('ktp', 'sim', 'paspor', 'kartu_pegawai', 'lainnya')
    ),
    id_doc_number_enc BYTEA,
    id_doc_number_masked TEXT,
    photo_object_key TEXT,
    planned_guest_count INTEGER NOT NULL DEFAULT 1 CHECK (planned_guest_count >= 1),
    actual_guest_count INTEGER CHECK (actual_guest_count IS NULL OR actual_guest_count >= 1),
    purpose_category TEXT NOT NULL,
    purpose_detail TEXT,
    letter_object_key TEXT,
    scheduled_start_at TIMESTAMPTZ,
    scheduled_end_at TIMESTAMPTZ,
    visitor_badge_number TEXT,
    checked_in_at TIMESTAMPTZ,
    checked_in_by UUID REFERENCES users(id) ON DELETE SET NULL,
    checked_out_at TIMESTAMPTZ,
    checked_out_by UUID REFERENCES users(id) ON DELETE SET NULL,
    privacy_consent_at TIMESTAMPTZ NOT NULL,
    privacy_policy_version TEXT NOT NULL,
    anonymized_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_visits_agency_status_created ON visits (agency_id, status, created_at DESC);
CREATE INDEX idx_visits_agency_schedule ON visits (agency_id, scheduled_start_at, scheduled_end_at);
CREATE INDEX idx_visits_agency_host_status ON visits (agency_id, host_user_id, status);
CREATE INDEX idx_visits_agency_department_created ON visits (agency_id, department_id, created_at DESC);
CREATE INDEX idx_visits_agency_anonymize ON visits (agency_id, anonymized_at, created_at);

CREATE TABLE visit_members (
    id UUID PRIMARY KEY,
    visit_id UUID NOT NULL REFERENCES visits(id) ON DELETE CASCADE,
    agency_id UUID NOT NULL REFERENCES agencies(id) ON DELETE RESTRICT,
    full_name TEXT NOT NULL,
    title_or_role TEXT,
    checked_in BOOLEAN NOT NULL DEFAULT FALSE,
    anonymized_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_visit_members_agency_visit ON visit_members (agency_id, visit_id);

CREATE TABLE visit_events (
    id UUID PRIMARY KEY,
    visit_id UUID NOT NULL REFERENCES visits(id) ON DELETE CASCADE,
    agency_id UUID NOT NULL REFERENCES agencies(id) ON DELETE RESTRICT,
    event_type TEXT NOT NULL,
    actor_user_id UUID REFERENCES users(id) ON DELETE SET NULL,
    note TEXT,
    metadata_json JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_visit_events_agency_visit_created ON visit_events (agency_id, visit_id, created_at DESC);

CREATE TABLE notifications (
    id UUID PRIMARY KEY,
    agency_id UUID NOT NULL REFERENCES agencies(id) ON DELETE RESTRICT,
    user_id UUID REFERENCES users(id) ON DELETE CASCADE,
    channel TEXT NOT NULL CHECK (channel IN ('email', 'in_app')),
    recipient TEXT NOT NULL,
    template TEXT NOT NULL,
    payload_json JSONB NOT NULL DEFAULT '{}'::jsonb,
    status TEXT NOT NULL CHECK (status IN ('pending', 'sent', 'failed')),
    read_at TIMESTAMPTZ,
    sent_at TIMESTAMPTZ,
    last_error TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_notifications_agency_user_unread ON notifications (agency_id, user_id, read_at, created_at DESC);
CREATE INDEX idx_notifications_agency_status ON notifications (agency_id, status, created_at);

CREATE TABLE audit_logs (
    id UUID PRIMARY KEY,
    agency_id UUID REFERENCES agencies(id) ON DELETE SET NULL,
    actor_user_id UUID REFERENCES users(id) ON DELETE SET NULL,
    action TEXT NOT NULL,
    target_type TEXT NOT NULL,
    target_id UUID,
    metadata_json JSONB NOT NULL DEFAULT '{}'::jsonb,
    ip_address TEXT,
    user_agent TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_audit_logs_agency_created ON audit_logs (agency_id, created_at DESC);
CREATE INDEX idx_audit_logs_agency_action ON audit_logs (agency_id, action, created_at DESC);
CREATE INDEX idx_audit_logs_actor_created ON audit_logs (actor_user_id, created_at DESC);
