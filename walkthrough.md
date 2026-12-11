# Walkthrough & Verifikasi Akhir — Portal Tamu Digital Multi-OPD

Dokumen ini merangkum arsitektur akhir, cara menjalankan sistem (pengembangan & Docker Compose produksi), kredensial demo seeder idempoten, serta hasil verifikasi pengujian end-to-end untuk **Milestone 5**.

---

## 1. Ringkasan Arsitektur & Konfigurasi Penyimpanan Eksternal

1. **Frontend SPA WebAssembly (`frontend/`)**:
   - Dibangun dengan **NSH (`nsh.dev`, Target Web)** menggunakan komponen adaptif pemerintahan (`src/i18n/id.ts` selaras dengan `GLOSSARY.md`).
   - Hasil build produksi: `frontend/.nsh/out/Portal Tamu Digital/` (`6.4 MB`).
   - Disajikan oleh **Caddy** (`Caddyfile`) dengan rewrite aset bundel (`/facades/*`, `/browser.*/*`, `nsh*`, `app.*.js`) baik dari akar `/` maupun rute *deep-link* bersarang (`/opd/:slug`, `/lacak/:code`, `/kiosk`, `/masuk`, `/resepsionis`, `/persetujuan`, `/admin`, `/induk`), sekaligus mem-proxy seluruh `/api/*` ke layanan `backend:8000`.
2. **Backend REST API, Worker & Scheduler (`backend/`)**:
   - Menggunakan **Laravel Rust** (`laravel_app`) dengan isolasi *tenant* berbasis `agency_id`, sesi cookie `HttpOnly` + perlindungan CSRF, enkripsi PII **AES-256-GCM** (`PII_ENCRYPTION_KEY`), dan token pelacakan acak ter-hash **SHA-256**.
   - **Docker Packaging** (`backend/Dockerfile` multi-stage + `backend/docker-entrypoint.sh`):
     - `backend`: menjalankan `migrate --force`, pengecekan opsional bucket S3 eksternal (`storage:init` non-blocking kecuali `STORAGE_INIT_STRICT=true`), seeding demo opsional (`SEED_DEMO=true`), lalu melayani HTTP `/api/v1/*` dan `/up`.
     - `worker` & `scheduler`: berbagi image `portal-tamu-backend:local` (`pull_policy: never`) masing-masing untuk `queue:work --queue=mail,default --concurrency=2` dan `schedule:work`.
3. **Layanan Data & Object Storage S3 Eksternal**:
   - **PostgreSQL 16**: tabel relasional utama, sesi (`sessions`), cache lock (`cache`), dan antrean (`jobs`).
   - **External S3-Compatible Object Storage**: menggunakan layanan S3 eksternal yang sudah tersedia melalui *env secrets* (`AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, `AWS_DEFAULT_REGION`, `AWS_BUCKET`, `AWS_ENDPOINT`, `AWS_USE_PATH_STYLE_ENDPOINT`). Untuk pengembangan/pengujian lokal terisolasi, tersedia profil opsional `docker compose --profile local-s3 up -d rustfs`.
   - **SMTP (`Mailpit` lokal / SMTP Pemda produksi)**: menerima pengiriman email notifikasi asinkron dari kontainer `worker`.

---

## 2. Panduan Cepat Menjalankan Stack Docker Compose

1. Salin `.env.example` menjadi `.env` dan isi *env secrets* layanan S3 eksternal (`AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, `AWS_ENDPOINT`, `AWS_BUCKET`), `APP_KEY`, dan `PII_ENCRYPTION_KEY`.
2. Pastikan bundel web frontend telah dibangun:
   ```bash
   cd frontend && nsh package --target web
   ```
3. Jalankan stack produksi/staging:
   ```bash
   docker compose up -d --build
   ```
   *(Khusus pengujian lokal bila ingin memakai kontainer RustFS bawaan sebagai endpoint S3 eksternal, jalankan `docker compose --profile local-s3 up -d rustfs` terlebih dahulu lalu teruskan variabel `AWS_*` menuju `http://host.docker.internal:9000`.)*
4. Akses aplikasi:
   - Portal Publik Web: `http://localhost:8080/`
   - Halaman OPD Diskominfo: `http://localhost:8080/opd/diskominfo`
   - Mode Kiosk Lobi: `http://localhost:8080/kiosk`
   - Masuk Pegawai / Admin / Portal Induk: `http://localhost:8080/masuk`
   - Healthcheck API langsung: `http://localhost:8000/api/v1/health`
   - Mailpit Web UI (lokal): `http://localhost:8025/`

Untuk konfigurasi produksi lengkap (`.env`, rotasi kunci PII, cron UU PDP, backup PostgreSQL & S3 eksternal, serta `Caddyfile.production` TLS/CSP), lihat [docs/OPERATIONS.md](file:///Users/bidangaptika/Projects/portal-tamu-digital/docs/OPERATIONS.md).

---

## 3. Data Seeder Demo Idempoten (`backend/database/seeders/demo.rs`)

Perintah `./backend db:seed --force` (atau otomatis saat `SEED_DEMO=true`) mengisi:
- **1 Portal Induk** (`super_admin` & `executive` lintas OPD tanpa akses PII mentah)
- **2 OPD lengkap** dengan kop surat, jam operasional WIB, Unit Kerja berhierarki (7 unit kerja), dan Lokasi ber-PIN Kiosk (3 lokasi):
  1. **`diskominfo`** — *Dinas Komunikasi dan Informatika* (wajib surat rombongan & wajib Kartu Tamu)
  2. **`bappeda`** — *Badan Perencanaan Pembangunan Daerah*
- **11 akun pengguna** mencakup seluruh 5 peran RBAC (kata sandi seluruh akun demo: **`PortalDemo2026!`**):

| Lingkup | Peran | Email | Keterangan |
| --- | --- | --- | --- |
| Portal Induk | `super_admin` | `superadmin@portal-tamu.local` | Manajemen OPD, Admin Awal, Overview & Audit Global |
| Portal Induk | `executive` | `pimpinan.induk@portal-tamu.local` | Dashboard Agregat Lintas OPD (*read-only*, tanpa PII) |
| DISKOMINFO | `agency_admin` | `admin@diskominfo.local` | Master OPD, Pengaturan, Ekspor, & *Unmask* PII |
| DISKOMINFO | `approver_host` | `budi.aptika@diskominfo.local` | Tuan Rumah / TU Bidang `APTIKA` |
| DISKOMINFO | `approver_host` | `dewi.sekret@diskominfo.local` | TU Subbag Umum (`UMUM`) |
| DISKOMINFO | `receptionist` | `resepsionis@diskominfo.local` | Meja Resepsionis / Satpam Lobi |
| DISKOMINFO | `executive` | `kadis@diskominfo.local` | Pimpinan OPD (`DISKOMINFO`) |
| BAPPEDA | `agency_admin` | `admin@bappeda.local` | Admin OPD Bappeda (`SEKRET`) |
| BAPPEDA | `approver_host` | `reza.perencanaan@bappeda.local` | Tuan Rumah Bidang `PERENCANAAN` |
| BAPPEDA | `receptionist` | `resepsionis@bappeda.local` | Meja Resepsionis / Satpam Bappeda |
| BAPPEDA | `executive` | `kaban@bappeda.local` | Pimpinan OPD (`BAPPEDA`) |

- **PIN Lokasi Kiosk Demo**:
  - `DISKOMINFO` — *Lobi Gedung Utama Diskominfo*: **`123456`**
  - `DISKOMINFO` — *Pos Layanan Command Center*: **`654321`**
  - `BAPPEDA` — *Lobi Utama Gedung Bappeda*: **`246810`**
- **10 Kunjungan Demo** di berbagai status (`submitted`, `approved`, `rescheduled`, `checked_in`, `checked_out`, `rejected`, `cancelled`, `expired`, `auto_closed_unreported`), termasuk tautan pelacakan langsung:
  - `/lacak/VST-20261211-DKI001?token=demo-token-diskominfo-approved-001` (Rombongan `Disetujui` + Tiket QR)
  - `/lacak/VST-20261211-DKI003?token=demo-token-diskominfo-rescheduled-003` (`Perlu Konfirmasi Jadwal Baru`)
  - `/lacak/VST-20261211-BPD002?token=demo-token-bappeda-approved-002` (Rombongan Bappeda `Disetujui`)

---

## 4. Pembaruan Fase 2 (IKM, Ruang Rapat & VIP, SSO Banjarmasin Pintar, dan Build Native)

Setelah baseline MVP Fase 1 di-commit, fitur Fase 2 berikut telah dibangun dan diintegrasikan:

1. **Survei Kepuasan Masyarakat / IKM (PermenPANRB No. 14/2017)**:
   - Tabel `visit_surveys` (`backend/database/migrations/2026_12_11_000004_create_visit_surveys_table.rs`) dan kalkulator domain (`backend/src/domain/ikm.rs`) untuk 9 unsur pelayanan (`u1_persyaratan` s.d. `u9_sarana` skala 1–4), NRR tertimbang, Nilai IKM (25–100), dan mutu pelayanan (**A** Sangat Baik / **B** Baik / **C** Kurang Baik / **D** Tidak Baik).
   - Formulir survei publik di halaman pelacakan tiket pasca `checked_out` / `auto_closed_unreported` (`POST /api/v1/public/visits/:code/survey`), plus agregat laporan OPD & Portal Induk (`GET /api/v1/agency/reports/ikm`, `GET /api/v1/parent/reports/ikm`).
2. **Manajemen Ruang Rapat & Protokol Tamu VIP**:
   - Tabel `meeting_rooms` & kolom protokol VIP pada `visits` (`2026_12_11_000005_add_meeting_rooms_and_vip_protocol.rs`), CRUD Ruang Rapat OPD (`GET/POST/PUT/DELETE /api/v1/agency/meeting-rooms`), deteksi bentrok jadwal/kapasitas ruangan di `backend/src/domain/schedule.rs`, dan penandaan protokol VIP (`PATCH /api/v1/agency/visits/:id/protocol`) disertai notifikasi prioritas ke resepsionis lobi.
3. **Integrasi SSO Banjarmasin Pintar (OAuth 2.0 / OIDC PKCE)**:
   - Kolom tertaut `sso_provider` / `sso_subject` pada `users` (`2026_12_11_000006_add_sso_fields_to_users.rs`), klien PKCE S256 & OIDC discovery (`backend/src/services/sso.rs`), serta handler `/api/v1/auth/sso/providers`, `/api/v1/auth/sso/banjarmasin-pintar/redirect`, `/api/v1/auth/sso/banjarmasin-pintar/callback`, dan `/api/v1/public/sso/autofill-consume`.
   - Pegawai/ASN di-auto-link berdasarkan `NIP` / email dengan login lokal tetap tersedia, sedangkan tamu publik opsional dapat mengisi formulir otomatis via tiket satu kali (`sso_autofill`) tanpa mewajibkan akun.
4. **Build Native Desktop & Konfigurasi Android/Windows/Linux**:
   - Konfigurasi `frontend/nsh.json` (`version: 0.2.0`, `build: 2`, `schemes: ["portaltamu"]`), modul `frontend/src/platform/serverConfig.ts` & `nativeBridge.ts`, modal **Pengaturan Server Backend API** (`ServerSettingsModal.tsx`) pada header & Mode Kiosk, workflow CI [`.github/workflows/native-release.yml`](.github/workflows/native-release.yml), serta panduan lengkap di [docs/NATIVE_BUILD.md](docs/NATIVE_BUILD.md).
   - *Catatan*: `WhatsAppDriver` sengaja tetap dipertahankan sebagai `stub`.

---

## 5. Ringkasan Verifikasi (Test Suites, Packaging & Riwayat E2E)

Seluruh pemeriksaan kode & paket berikut lulus setelah perubahan kode terakhir:

1. **Backend Rust (`backend/`)**:
   - `cargo fmt --manifest-path backend/Cargo.toml --check`: lulus (`exit 0`).
   - `cargo clippy --manifest-path backend/Cargo.toml --offline --all-targets -- -D warnings`: lulus (`0` warning).
   - `cargo test --manifest-path backend/Cargo.toml --offline`: **59 lulus, 0 gagal** (`13` unit test di `src/lib.rs` + `46` integration test di 16 suite: `admin_and_parent_crud` 3, `api` 2, `auth` 5, `crypto_pii` 5, `ikm_surveys` 2, `kiosk` 2, `meeting_rooms_and_vip` 2, `notifications_and_mail` 4, `public_visits` 4, `rbac_isolation` 3, `reports_and_exports` 3, `scheduler_uupdp` 3, `seeder_demo` 2, `sso_banjarmasin_pintar` 3, `storage_s3` 1, `visit_lifecycle` 2).
2. **Frontend NSH (`frontend/`)**:
   - `nsh check`: lulus (`exit 0`).
   - `nsh test`: **10 passed, 0 failed** (`App.test.tsx`).
   - `nsh package --target web`: menghasilkan `frontend/.nsh/out/Portal Tamu Digital` (**6.5 MB** laporan bundler).
   - `nsh package --target macos`: menghasilkan aplikasi Desktop `frontend/.nsh/out/Portal Tamu Digital.app` (**18 MB** di disk).
3. **Riwayat Verifikasi End-to-End Docker Compose (Baseline Fase 1 MVP, `:8080`, `:8000`, `:8025`, External S3 `:9000`)**:
   - Sebelum pembaruan Fase 2, seluruh 7 layanan (`postgres`, `rustfs` profil `local-s3`, `mailpit`, `backend`, `worker`, `scheduler`, `caddy`) telah terverifikasi `Up` / `healthy`, `db:seed --force` idempoten, serta alur penuh E2E Caddy `:8080` dan render browser (`/`, `/opd/diskominfo`, `/lacak/VST-20261211-DKI001?token=demo-token-diskominfo-approved-001`, `/kiosk`, `/masuk`) lulus tanpa galat konsol ataupun gagal muat aset. *(Rebuild kontainer Docker untuk skema/fitur Fase 2 dapat dijalankan ulang dengan `docker compose up -d --build` sebelum rilis).*
