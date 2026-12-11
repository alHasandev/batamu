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

## 4. Ringkasan Verifikasi (Test Suites, Packaging & E2E Docker Compose)

Seluruh pemeriksaan berikut lulus setelah perubahan kode/konfigurasi terakhir:

1. **Backend Rust (`backend/`)**:
   - `cargo fmt --manifest-path backend/Cargo.toml --check`: lulus (`exit 0`).
   - `cargo clippy --manifest-path backend/Cargo.toml --offline --all-targets -- -D warnings`: lulus (`0` warning).
   - `cargo test --manifest-path backend/Cargo.toml --offline`: **49 lulus, 0 gagal** (`10` unit test di `src/lib.rs` + `39` integration test di 13 suite: `admin_and_parent_crud` 3, `api` 2, `auth` 5, `crypto_pii` 5, `kiosk` 2, `notifications_and_mail` 4, `public_visits` 4, `rbac_isolation` 3, `reports_and_exports` 3, `scheduler_uupdp` 3, `seeder_demo` 2, `storage_s3` 1, `visit_lifecycle` 2).
2. **Frontend NSH (`frontend/`)**:
   - `nsh check`: lulus (`exit 0`).
   - `nsh test`: **6 passed, 0 failed** (`App.test.tsx`).
   - `nsh package --target web`: menghasilkan `frontend/.nsh/out/Portal Tamu Digital` (**6.4 MB**).
3. **End-to-End Docker Compose Live (`:8080`, `:8000`, `:8025`, External S3 test endpoint `:9000`)**:
   - seluruh 7 layanan (`postgres`, `rustfs` profil `local-s3`, `mailpit`, `backend`, `worker`, `scheduler`, `caddy`) berstatus `Up` / `healthy`;
   - `docker compose exec -T backend ./backend db:seed --force` terbukti idempoten (`13.8ms`);
   - verifikasi alur penuh via Caddy `:8080` (`e2e_verify.py`): SPA *deep links* & aset `/facades/*`, proxy `/api/*`, pengajuan kunjungan rombongan multipart (PDF + PNG ke S3), isolasi lintas OPD (`404` & `403`), approval + tiket QR SVG/PNG, check-in/check-out resepsionis, Kiosk unlock/lock, unggah logo OPD, `unmask-pii` ber-Audit Log, ekspor CSV/XLSX/PDF, agregat Portal Induk tanpa PII mentah, dan pengiriman email asinkron oleh `worker` ke Mailpit `:8025`;
   - verifikasi render nyata di browser WebView pada `/`, `/opd/diskominfo`, `/lacak/VST-20261211-DKI001?token=demo-token-diskominfo-approved-001`, `/kiosk`, dan `/masuk` lulus tanpa galat konsol ataupun gagal muat aset.
