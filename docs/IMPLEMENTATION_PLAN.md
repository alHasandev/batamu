# Rencana Implementasi — Portal Tamu Digital / Layanan Kunjungan Digital (Multi-OPD Pemerintahan)

Dokumen ini mencatat rencana implementasi teknis final yang disepakati untuk **Fase 1 (MVP Siap Produksi)** beserta peta jalan Fase 2.

---

## 1. Ringkasan Tujuan & Stack Final

Membangun aplikasi web **Portal Tamu Digital / Layanan Kunjungan Digital** generik untuk pemerintahan Indonesia dengan model **Multi-OPD terpusat** (1 Portal Induk menaungi banyak OPD dengan isolasi data ketat).

**Stack Final (Ekosistem Rust Penuh):**
- **Frontend / Client**: **NSH (`nsh.dev`)** — TSX + Tailwind (`--template ts`), target utama **Web (`--target web`)** di Fase 1, struktur komponen siap build **Native Tablet Kiosk (Android/iOS)** di Fase 2.
- **Backend API**: **Laravel Rust (`laravel-rust`, API-only)** — memanfaatkan routing API, input tervalidasi, autentikasi/policy, `Storage::disk("s3")`, `mail`, `queue`, dan scheduler (tanpa Inertia/SSR karena UI ditangani NSH).
- **Database**: **PostgreSQL 16** (feature flag `database-postgres`).
- **Object Storage**: **External S3-Compatible Storage** (layanan S3 eksternal yang sudah ada — dikonfigurasi via env secrets `AWS_*`) terhubung ke `Storage::disk("s3")` (feature flag `s3`) untuk foto wajah, logo OPD, dan lampiran surat permohonan. Emulator S3 lokal (seperti RustFS/MinIO) hanya dipakai secara opsional saat pengembangan lokal.
- **Notifikasi & Email**: **Email SMTP** (Mailpit untuk dev) & **In-App Notifications** aktif di Fase 1, dengan abstraksi driver siap plug-in **WhatsApp Gateway** di Fase 2.
- **Reverse Proxy & Deployment**: **Docker Compose** + **Caddy** (melayani paket statis NSH Web + proxy `/api/*` ke Laravel Rust API).

**Cakupan Fase 1**: Kunjungan Terjadwal (individu & rombongan + approval 1 tahap fleksibel + Tiket Kunjungan QR *guest-first*), Tamu Langsung (*Walk-in*) via Meja Resepsionis & Mode Kiosk Mandiri (+ Kartu Tamu opsional & *auto-close* akhir hari *"Belum Lapor Pulang"*), kepatuhan **UU PDP** (*consent*, enkripsi AES-256-GCM + *masking*, isolasi PII per OPD, *Audit Log* untuk *unmask*, dan auto-anonimisasi retensi 1 tahun), serta ekspor **CSV/XLSX & PDF Rekap berkop OPD**.

---

## 2. Arsitektur & Siklus Hidup Domain

```mermaid
flowchart LR
    subgraph Clients["Frontend NSH (nsh.dev — TSX + Tailwind, --target web)"]
        Pub["Portal Publik\n(/ & /opd/:slug)"]
        Kiosk["Mode Kiosk Mandiri\n(Tablet Lobi)"]
        Ops["Meja Resepsionis &\nPanel TU / Tuan Rumah"]
        Admin["Panel Admin OPD &\nPortal Induk Eksekutif"]
    end

    Proxy["Reverse Proxy\n(Caddy)"]

    subgraph Backend["Laravel Rust API-Only (laravel-rust)"]
        API["src/routes/api.rs\n(Valid<T>, Authenticated<User>, #[policy], AgencyScope)"]
        Domain["src/domain & src/services\n(State Machine, PII AES-256-GCM, QR, PDF/XLSX)"]
        Jobs["Laravel Queue & Console Scheduler\n(EOD Auto-Close, UU PDP Anonymizer, Mail/Notify)"]
    end

    DB[("PostgreSQL 16\n(database-postgres,\nagency_id Scoped)")]
    S3[("External S3 Storage\n(Configured via Env Secrets)\nFoto, Logo & Surat PDF")]
    Mail["Mail / Notification Driver\n(SMTP aktif; WA stub Fase 2)"]

    Pub & Kiosk & Ops & Admin --> Proxy
    Proxy --> API
    API --> Domain
    Domain --> DB
    Domain --> S3
    Jobs --> DB
    Jobs --> S3
    Jobs --> Mail
```

### State Machine Kunjungan

```mermaid
stateDiagram-v2
    [*] --> submitted : Pra-registrasi Publik (Terjadwal)
    [*] --> checked_in : Daftar Walk-in (Resepsionis / Kiosk)

    submitted --> approved : Setujui (TU / Tuan Rumah)
    submitted --> rejected : Tolak + Alasan
    submitted --> rescheduled : Usul Jadwal Ulang
    submitted --> cancelled : Dibatalkan
    submitted --> expired : Lewat Hari-H (Job)

    rescheduled --> approved : Dikonfirmasi
    rescheduled --> cancelled : Dibatalkan

    approved --> checked_in : Scan QR / Kode di Lobi
    approved --> cancelled : Dibatalkan
    approved --> expired : Tidak Hadir Lewat Hari-H (Job)

    checked_in --> checked_out : Scan / Tombol Check-out
    checked_in --> auto_closed_unreported : Tutup Otomatis Akhir Hari

    rejected --> [*]
    cancelled --> [*]
    expired --> [*]
    checked_out --> [*]
    auto_closed_unreported --> [*]
```

*Catatan*: Aksi **Delegasikan** (*delegate*) dapat dilakukan pada status `submitted` atau `approved` untuk memindahkan `department_id`/`host_user_id` dalam OPD yang sama dan dicatat pada `visit_events`.

### Matriks 5 Peran RBAC

| Peran (`role`) | Cakupan | Akses PII Tamu | Kapabilitas Utama |
| --- | --- | --- | --- |
| **Super Admin Induk** (`super_admin`) | Lintas OPD | **Ditolak (hanya agregat & audit)** | Kelola OPD, buat Admin OPD awal, statistik agregat Pemda, Audit Log global |
| **Admin OPD** (`agency_admin`) | 1 OPD | Ter-*masking*; *unmask* tercatat Audit Log | Master Unit Kerja, Lokasi (+ PIN Kiosk), Pegawai, Pengaturan OPD, seluruh kunjungan & ekspor |
| **TU / Approver & Tuan Rumah** (`approver_host`) | 1 OPD | Ter-*masking* | Setujui, tolak, jadwalkan ulang, delegasikan kunjungan; lihat jadwal tamu |
| **Resepsionis / Satpam** (`receptionist`) | 1 OPD | Ter-*masking* (verifikasi lobi) | Scan QR / cari kode, input *walk-in*, konfirmasi jumlah rombongan, Kartu Tamu, check-in/out |
| **Pimpinan** (`executive`) | Induk atau 1 OPD | **Hanya agregat / tanpa PII mentah** | Dashboard analitik & unduh laporan rekap (*read-only*) |

---

## 3. Skema Database PostgreSQL (`0001_initial_schema.sql`)

1. **`agencies`**: `id (UUID PK)`, `slug (TEXT UNIQUE)`, `name`, `short_name`, `logo_object_key`, `letterhead_json`, `operating_hours_json`, `require_letter_for_group`, `use_visitor_badge`, `pii_retention_days (default 365)`, `is_active`, timestamps.
2. **`departments`**: `id`, `agency_id (FK)`, `parent_id (FK nullable)`, `name`, `code`, `is_active`, timestamps.
3. **`locations`**: `id`, `agency_id (FK)`, `name`, `address`, `kiosk_pin_hash`, `is_active`, timestamps.
4. **`users`**: `id`, `agency_id (FK nullable — NULL khusus super_admin / executive induk)`, `department_id (FK nullable)`, `role`, `nip`, `email (UNIQUE)`, `full_name`, `job_title`, `password_hash`, `is_active`, timestamps.
5. **`visits`**: `id`, `agency_id (FK)`, `department_id (FK)`, `location_id (FK nullable)`, `host_user_id (FK nullable)`, `visit_code (UNIQUE)`, `tracking_token_hash`, `visit_kind ('scheduled'|'walk_in')`, `party_type ('individual'|'group')`, `status`, `visitor_name`, `visitor_origin`, `visitor_phone_enc (BYTEA)`, `visitor_phone_masked`, `visitor_email`, `id_doc_type`, `id_doc_number_enc (BYTEA)`, `id_doc_number_masked`, `photo_object_key`, `planned_guest_count`, `actual_guest_count`, `purpose_category`, `purpose_detail`, `letter_object_key`, `scheduled_start_at`, `scheduled_end_at`, `visitor_badge_number`, `checked_in_at`, `checked_in_by`, `checked_out_at`, `checked_out_by`, `privacy_consent_at`, `privacy_policy_version`, `anonymized_at`, timestamps.
6. **`visit_members`**: `id`, `visit_id (FK CASCADE)`, `agency_id (FK)`, `full_name`, `title_or_role`, `checked_in`, `anonymized_at`.
7. **`visit_events`**: `id`, `visit_id (FK CASCADE)`, `agency_id (FK)`, `event_type`, `actor_user_id`, `note`, `metadata_json`, `created_at`.
8. **`notifications`**: `id`, `agency_id`, `user_id`, `channel`, `recipient`, `template`, `payload_json`, `status`, `read_at`, `sent_at`, `last_error`, `created_at`.
9. **`audit_logs`**: `id`, `agency_id`, `actor_user_id`, `action`, `target_type`, `target_id`, `metadata_json`, `ip_address`, `user_agent`, `created_at`.

---

## 4. Kontrak Endpoint REST (`/api/v1`)

- **`public/*`**:
  - `GET /public/agencies` & `GET /public/agencies/{slug}`
  - `POST /public/agencies/{slug}/visits` (multipart + validasi consent + cek bentrok non-blocking)
  - `GET /public/visits/{code}?token=...` & `GET /public/visits/{code}/qr?token=...`
  - `POST /public/visits/{code}/confirm-reschedule` & `POST /public/visits/{code}/cancel`
- **`auth/*`**: `POST /auth/login`, `POST /auth/logout`, `GET /auth/me`, `POST /auth/change-password`.
- **`kiosk/*`**: `POST /kiosk/unlock`, `POST /kiosk/walk-in`, `POST /kiosk/scan`.
- **`agency/*` (scoped `AgencyScope` + `#[policy]`)**:
  - `GET /agency/visits`, `GET /agency/visits/{id}`, `POST /agency/visits/{id}/unmask-pii` (khusus `agency_admin` + wajib Audit Log)
  - `POST /agency/visits/{id}/{approve,reject,reschedule,delegate,check-in,check-out}`
  - `POST /agency/visits/walk-in`
  - CRUD `/agency/departments`, `/agency/locations` (+ PIN Kiosk), `/agency/users`, `PUT /agency/settings`
  - `GET /agency/reports/summary`, `GET /agency/reports/export?format=csv|xlsx|pdf`
- **`parent/*` (`super_admin` & `executive` induk — tanpa PII mentah)**:
  - CRUD `/parent/agencies`, `POST /parent/agencies/{id}/admin-user`
  - `GET /parent/reports/overview`, `GET /parent/audit-logs`
- **`notifications/*`**: `GET /notifications`, `POST /notifications/{id}/read`.

---

## 5. Tahapan Milestone Fase 1 & Peta Jalan Fase 2

1. **M0 — Dokumen Domain, Toolchain & Bootstrap**: `GLOSSARY.md`, 4 ADR, `PRD.md`, `ARCHITECTURE.md`, `README.md`, `TODO.md`, `docker-compose.yml` (Postgres + Mailpit + S3 eksternal via `.env`), `.env.example`, `Caddyfile`, instalasi `rustup` + `laravel` CLI + `nsh` CLI, serta scaffold `backend/` (Laravel Rust API-only) + `frontend/` (NSH `--template ts`).
2. **M1 — Fondasi Backend Laravel Rust**: migrasi PostgreSQL, Auth + RBAC 5 peran (`#[policy]` + `AgencyScope`), enkripsi/masking PII AES-256-GCM, integrasi `Storage::disk("s3")` ke layanan S3 eksternal, dan `audit_logs`.
3. **M2 — Siklus Kunjungan & Lobi**: endpoint publik, pra-registrasi individu/rombongan, tracking token + QR, approval/reject/reschedule/delegate, *walk-in*, check-in/out resepsionis, dan Kiosk unlock.
4. **M3 — Laporan, Ekspor, Queue & Scheduler**: statistik OPD & Portal Induk, ekspor CSV/XLSX/PDF berkop OPD, task scheduler (*EOD auto-close*, *expire visits*, *UU PDP auto-anonymizer* termasuk hapus objek di S3), serta queue notifikasi Email SMTP + in-app.
5. **M4 — Frontend NSH (Target Web)**: Portal Publik (`/` & `/opd/:slug`), Pelacakan & Tiket QR, Mode Kiosk Mandiri, Meja Resepsionis, Panel Persetujuan TU/Tuan Rumah, Panel Admin OPD & Laporan, serta Portal Induk Eksekutif.
6. **M5 — Verifikasi & Packaging**: pengujian otomatis penuh, seed data demo (1 Induk + 2 OPD + 5 peran), dan uji end-to-end melalui Docker Compose + Caddy.

**Fase 2 Backlog**: WhatsApp Gateway driver, Survei Kepuasan/IKM, SSO/OIDC Pemda, Native Tablet Kiosk build (Android/iOS via NSH + kamera `nsh-extra`), Manajemen Ruang Rapat, dan Protokol Tamu VIP.

---

## 6. Strategi Verifikasi

- **Backend (`cd backend && cargo test`)**: `#[laravel::test]`, `storage::fake()`, `mail::fake()`, `queue::fake()` untuk state machine, kriptografi UU PDP, alur kunjungan penuh, isolasi lintas OPD (`403/404`), penolakan PII di `super_admin`, Audit Log `unmask-pii`, dan output CSV/XLSX/PDF berkop OPD.
- **Frontend (`cd frontend && nsh package --target web`)**: memastikan kompilasi TSX + Tailwind serta paket statis target Web tanpa error.
- **End-to-End Docker (`docker compose up --build`)**: uji alur tamu publik → verifikasi upload/download berkas pada layanan S3 eksternal (`AWS_*` env secrets) & Mailpit (`:8025`) → approval/delegasi → check-in/out Resepsionis & Kiosk → ekspor laporan → verifikasi Audit Log di Portal Induk.
