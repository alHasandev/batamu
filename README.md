# Portal Tamu Digital / Layanan Kunjungan Digital (Multi-OPD Pemerintahan)

Aplikasi web dan native **Portal Tamu Digital** yang dirancang generik untuk lingkungan pemerintahan Indonesia dengan arsitektur **Multi-OPD terpusat** (1 Portal Induk menaungi banyak OPD secara terisolasi), mendukung **Kunjungan Terjadwal** (individu & rombongan), **Tamu Langsung (*Walk-in*)**, **Meja Resepsionis**, **Mode Kiosk Mandiri**, **Survei IKM (PermenPANRB 14/2017)**, **Manajemen Ruang Rapat & Protokol Tamu VIP**, **SSO Banjarmasin Pintar (OAuth2/OIDC PKCE)**, serta kepatuhan privasi **UU PDP (UU No. 27 Tahun 2022)**.

---

## Ringkasan Arsitektur & Tech Stack

| Lapisan | Teknologi | Peran |
| --- | --- | --- |
| **Frontend / Client** | **NSH (`nsh.dev`)** — TSX + Tailwind (`web`, Desktop `macos`/`windows`/`linux`, Tablet `android`) | Portal Publik, Pelacakan & Tiket QR + Survei IKM, Mode Kiosk, Meja Resepsionis, Panel Approver/Admin OPD, Portal Induk |
| **Backend API** | **Laravel Rust (`laravel-rust`, API-only)** | REST API `/api/v1`, RBAC 5 peran, `AgencyScope`, enkripsi PII AES-256-GCM, ekspor CSV/XLSX/PDF, Queue & Scheduler |
| **Database** | **PostgreSQL 16** | Penyimpanan relasional dengan partisi logis `agency_id` |
| **Object Storage** | **External S3-Compatible Storage** (env secrets `AWS_*`) | Penyimpanan foto tamu, logo OPD, dan lampiran surat permohonan via `Storage::disk("s3")` |
| **Mail Dev & Proxy** | **Mailpit** + **Caddy** | Uji pengiriman email lokal (`:8025`) dan reverse proxy terpadu |

---

## Dokumentasi Proyek

- [GLOSSARY.md](./GLOSSARY.md) — Kosakata domain kanonis & padanan istilah kode
- [docs/PRD.md](./docs/PRD.md) — Product Requirements Document (ruang lingkup, peran, user stories, acceptance criteria)
- [docs/IMPLEMENTATION_PLAN.md](./docs/IMPLEMENTATION_PLAN.md) — Rencana implementasi teknis, skema DB, kontrak API, & verifikasi
- [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md) — Detail arsitektur Multi-OPD, UU PDP, S3 eksternal, dan NSH Web
- [docs/OPERATIONS.md](./docs/OPERATIONS.md) — Panduan operasional, keamanan kunci PII, cron UU PDP, backup, & TLS produksi
- [docs/NATIVE_BUILD.md](./docs/NATIVE_BUILD.md) — Panduan build aplikasi Desktop/Android, Pengaturan Server runtime, deep-link SSO, & Kiosk Android
- [walkthrough.md](./walkthrough.md) — Laporan ringkasan implementasi, verifikasi tes/packaging, & kredensial demo
- [TODO.md](./TODO.md) — Checklist progres pengerjaan Milestone 0–5 & Fase 2
- **Architecture Decision Records (ADR)**:
  - [ADR-0001: Multi-OPD Shared DB dengan Isolasi PII Ketat](./docs/adr/0001-multi-opd-shared-db-with-strict-pii-isolation.md)
  - [ADR-0002: Frontend NSH dengan Laravel Rust API-Only dan Object Storage S3 Eksternal](./docs/adr/0002-nsh-client-with-laravel-rust-api-and-rustfs.md)
  - [ADR-0003: Enkripsi, Masking, Audit Unmask & Anonimisasi Otomatis UU PDP](./docs/adr/0003-uu-pdp-encryption-masking-and-auto-anonymization.md)
  - [ADR-0004: Akses Tamu Tanpa Akun (Guest-First) dengan Tracking Token Ter-hash](./docs/adr/0004-guest-first-signed-tracking-tokens.md)

---

## Prasyarat Toolchain Lokal

Pastikan perangkat pengembang telah memasang:
1. **Rust Toolchain (`rustup`, `rustc`, `cargo`)**:
   ```bash
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
   ```
2. **Laravel CLI** (mendukung `--rust`):
   ```bash
   curl -fsSL https://laravel.com/install.sh | sh
   ```
3. **NSH CLI (`nsh.dev`)**:
   ```bash
   curl -fsSL https://nsh.dev/install.sh | sh
   ```
4. **Node.js (LTS)** & **Docker + Docker Compose**.

---

## Quickstart Pengembangan Lokal

1. Salin berkas environment dan isi *secrets* layanan S3 eksternal (`AWS_ENDPOINT`, `AWS_BUCKET`, `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`):
   ```bash
   cp .env.example .env
   ```
2. Jalankan layanan infrastruktur lokal (PostgreSQL & Mailpit; tambahkan `--profile local-s3 up -d` hanya jika butuh emulator S3 lokal tanpa S3 eksternal):
   ```bash
   docker compose up -d postgres mailpit
   ```
   - **Mailpit UI**: `http://localhost:8025`
   - **Object Storage S3**: menggunakan endpoint eksternal yang dikonfigurasi pada `.env` secrets (`AWS_*`)
3. Jalankan backend Laravel Rust API (di `backend/`):
   ```bash
   cd backend && cargo test && cargo run
   ```
4. Jalankan/package frontend NSH (di `frontend/`):
   ```bash
   cd frontend && nsh run --target web
   # atau build produksi:
   nsh package --target web
   ```

---

## Menjalankan Full-Stack via Docker Compose

### Pengembangan / Demo Lokal (`docker-compose.yml`)

Setelah paket web frontend tersedia (`cd frontend && nsh package --target web`) dan kredensial S3 eksternal diatur pada `.env` (atau env secrets), seluruh stack demo (**Caddy `:8080` + NSH Web + Laravel Rust API `:8000` + Queue Worker + Scheduler UU PDP + PostgreSQL 16 + Mailpit `:8025`**) dapat dijalankan sekaligus:

```bash
docker compose up --build -d
```

- **Portal Web Terpadu (via Caddy)**: `http://localhost:8080`
- **Backend API langsung**: `http://localhost:8000/api/v1/health`
- **Mailpit UI**: `http://localhost:8025`
- **Object Storage S3**: terhubung ke layanan S3 eksternal sesuai `.env` secrets (`AWS_*`)

### Deployment Produksi HTTPS (`docker-compose.prod.yml`)

Untuk lingkungan produksi, gunakan [`.env.production.example`](./.env.production.example), [`Caddyfile.production`](./Caddyfile.production), dan [`docker-compose.prod.yml`](./docker-compose.prod.yml) (tanpa Mailpit/emulator S3 lokal, TLS otomatis Let's Encrypt, dan *fail-fast* validasi kunci rahasia):

```bash
cp .env.production.example .env.production
# Isi PUBLIC_DOMAIN, ACME_EMAIL, APP_KEY, PII_ENCRYPTION_KEY, POSTGRES_PASSWORD, AWS_*, & MAIL_* di .env.production
cd frontend && nsh package --target web && cd ..
docker compose -f docker-compose.prod.yml --env-file .env.production up -d --build
```

Detail kredensial demo, rotasi kunci, dan panduan deployment produksi tersedia di [docs/OPERATIONS.md](./docs/OPERATIONS.md).
