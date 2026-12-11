# Checklist Pengerjaan — Portal Tamu Digital Multi-OPD

Checklist ini melacak seluruh progres pembangunan dari prasyarat toolchain, Milestone 0 hingga Milestone 5 (Fase 1 MVP), serta backlog Fase 2.

---

## Prasyarat Toolchain Lokal
- [x] Verifikasi Node.js, npm, Docker CLI, dan PostgreSQL client
- [x] Pasang Rust toolchain (`rustup` / `rustc` 1.100.1 / `cargo`)
- [x] Pasang NSH CLI (`nsh` 0.9.0 via `nsh.dev/install.sh`)
- [x] Pasang Laravel CLI (`laravel` via `laravel.com/install.sh`)
- [x] Pastikan Docker daemon aktif untuk menjalankan container infrastruktur

---

## Milestone 0 — Dokumen Domain, Infrastruktur & Bootstrap Monorepo
- [x] Inisialisasi Git & `.gitignore`
- [x] Buat [GLOSSARY.md](./GLOSSARY.md) (kosakata domain kanonis + padanan kode)
- [x] Buat 4 ADR di `docs/adr/` (`0001` s.d. `0004`)
- [x] Buat [docs/PRD.md](./docs/PRD.md), [docs/IMPLEMENTATION_PLAN.md](./docs/IMPLEMENTATION_PLAN.md), [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md), dan [README.md](./README.md)
- [x] Buat `.env.example`, `docker-compose.yml` (PostgreSQL 16 + Mailpit + S3 eksternal via env secrets), dan `Caddyfile`
- [x] Scaffold `backend/` dengan `laravel new backend --rust` dan konfigurasi mode API-only (`database-postgres` + `s3` eksternal + `GET /api/v1/health`)
- [x] Scaffold `frontend/` dengan `nsh init frontend --template ts` + modul i18n `id.ts`, typed API client, dan shell UI awal
- [x] Gerbang Verifikasi M0: `docker compose config`, `cargo test` (`backend/`), dan `nsh package --target web` (`frontend/`) lolos

---

## Milestone 1 — Fondasi Backend Laravel Rust (Keamanan, Multi-OPD & Storage)
- [x] Tulis migrasi `0001_initial_schema.sql` (9 tabel + indeks komposit `agency_id`)
- [x] Implementasikan model & repository dasar (`Agency`, `Department`, `Location`, `User`, `Visit`, `VisitMember`, `VisitEvent`, `Notification`, `AuditLog`)
- [x] Implementasikan Auth (Argon2id + cookie `HttpOnly` + CSRF + rate limit login) & endpoint `/api/v1/auth/*`
- [x] Implementasikan `AgencyScope` middleware & `#[policy]` untuk 5 peran RBAC (`super_admin`, `agency_admin`, `approver_host`, `receptionist`, `executive`)
- [x] Implementasikan layanan kriptografi PII (`AES-256-GCM` + *masking* NIK/HP + hash SHA-256 token pelacakan)
- [x] Implementasikan abstraksi `Storage::disk("s3")` menuju layanan S3 eksternal (validasi MIME/ukuran, upload foto & surat, signed download)
- [x] Implementasikan pencatat `audit_logs` & endpoint `POST /api/v1/agency/visits/{id}/unmask-pii`
- [x] Uji integrasi M1: isolasi lintas OPD (`403`/`404`), penolakan PII oleh `super_admin`, dan pencatatan Audit Log

---

## Milestone 2 — Siklus Kunjungan, Lobi & Mode Kiosk
- [x] Implementasikan domain murni `visit_state.rs` (state machine + uji unit seluruh transisi valid & ilegal)
- [x] Implementasikan pengecekan jam operasional & deteksi bentrok jadwal Tuan Rumah non-blocking (`schedule.rs`)
- [x] Implementasikan endpoint publik `/api/v1/public/*` (daftar OPD, detail OPD, ajukan kunjungan individu/rombongan, lacak status, konfirmasi reschedule, batalkan, QR SVG/PNG)
- [x] Implementasikan aksi approval OPD (`approve`, `reject`, `reschedule`, `delegate`) & pencatatan `visit_events`
- [x] Implementasikan operasional lobi Resepsionis (`walk-in`, `check-in` dengan `actual_guest_count` & `visitor_badge_number`, `check-out`)
- [x] Implementasikan endpoint Mode Kiosk (`/api/v1/kiosk/unlock`, `walk-in`, `scan`)
- [x] Uji integrasi M2: alur lengkap terjadwal individu & rombongan, *walk-in*, Kiosk, dan QR check-in/out

---

## Milestone 3 — Laporan, Ekspor, Queue Notifikasi & Scheduler UU PDP
- [x] Implementasikan agregasi statistik OPD (`/api/v1/agency/reports/summary`) & Portal Induk (`/api/v1/parent/reports/overview`)
- [x] Implementasikan generator ekspor **CSV**, **Excel (XLSX)**, dan **PDF Rekap/Buku Tamu berkop OPD**
- [x] Implementasikan Laravel Queue job pengiriman Email SMTP (`lettre`) + In-App Notifications (`/api/v1/notifications/*`) + stub `WhatsAppDriver`
- [x] Implementasikan Console Scheduler:
  - [x] `auto_close_eod` (ubah `checked_in` lewat jam tutup + 60m → `auto_closed_unreported`)
  - [x] `expire_visits` (ubah `submitted`/`approved` lewat tanggal → `expired`)
  - [x] `anonymize_expired_pii` (anonimkan PII & hapus objek foto/surat di S3 melewati `pii_retention_days`)
- [x] Uji integrasi M3: ekspor CSV/XLSX/PDF valid, `mail::fake()`, dan verifikasi job anonimisasi UU PDP & auto-close

---

## Milestone 4 — Frontend NSH (`nsh.dev`, Target Web)
- [x] Rancang sistem komponen UI & tema formal-modern pemerintahan (`i18n/id.ts`, token warna, layout adaptif)
- [x] Portal Publik: Beranda Portal Induk + Halaman OPD (`/opd/:slug`) + Form Pengajuan Individu/Rombongan + Pelacakan & Tiket QR (`/lacak/:code`)
- [x] Mode Kiosk Mandiri: layar *unlock* PIN Lokasi, menu sentuh *walk-in* & scan QR/kode, auto-reset layar konfirmasi
- [x] Meja Resepsionis / Satpam: kotak fokus USB/HID QR Scanner, tab status kunjungan harian, modal check-in (jumlah hadir & Kartu Tamu), modal cepat *walk-in*, check-out 1 klik
- [x] Panel TU / Tuan Rumah: antrean permohonan, pratinjau lampiran surat, aksi Setujui/Tolak/Jadwalkan Ulang/Delegasikan
- [x] Panel Admin OPD & Laporan: CRUD Unit Kerja, Lokasi (+ PIN Kiosk), Pegawai, Pengaturan OPD (kop, jam kerja, retensi), tombol *unmask* PII berkonfirmasi, serta ekspor CSV/XLSX/PDF
- [x] Portal Induk Eksekutif: manajemen OPD & admin awal, dashboard agregat lintas OPD (tanpa PII), dan penampil Audit Log global

---

## Milestone 5 — Verifikasi Akhir, Seed Demo & Packaging Produksi
- [x] Buat seeder data demo (1 Portal Induk + 2 OPD lengkap dengan kop, unit kerja, lokasi, dan akun 5 peran)
- [x] Jalankan seluruh test suite backend (`cargo test`) dan frontend (`nsh package --target web`)
- [x] Uji end-to-end lengkap via `docker compose up --build` (Caddy + NSH Web + Laravel Rust + PostgreSQL + External S3 + Mailpit)
- [x] Buat `walkthrough.md` dan dokumentasi operasional deployment produksi

---

## Backlog Fase 2
- [ ] Aktivasi `WhatsAppDriver` (Fonnte / Wablas / WhatsApp Cloud API) — *sengaja ditunda*
- [x] Survei Kepuasan Masyarakat / IKM pasca check-out (PermenPANRB No. 14 Tahun 2017: 9 unsur U1–U9, NRR, nilai IKM 25–100, mutu pelayanan A/B/C/D)
- [x] Integrasi SSO / OIDC Banjarmasin Pintar (OAuth 2.0 + OIDC PKCE untuk Pegawai/ASN + auto-link NIP/email & isi otomatis tamu publik opsional)
- [x] Build Native Desktop & Tablet Kiosk (Web, macOS `.app`, konfigurasi Android/Windows/Linux, Pengaturan Server runtime, `portaltamu://` deep-link SSO, serta panduan CI & Lock Task Kiosk)
- [x] Manajemen Ruang Rapat & Protokol Tamu VIP (CRUD Ruang Rapat per Lokasi, deteksi bentrok jadwal & kapasitas, serta penandaan Tamu VIP & notifikasi prioritas resepsionis)
