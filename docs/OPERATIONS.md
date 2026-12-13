# Panduan Operasional & Deployment Produksi — Batamu

Dokumen ini menjadi rujukan operasional standar (*runbook*) untuk men-deploy, mengonfigurasi, memelihara, dan mencadangkan aplikasi **Batamu** pada lingkungan staging maupun produksi.

---

## 1. Arsitektur Layanan Produksi

Pada lingkungan produksi berbasis kontainer (`docker-compose.yml`), seluruh layanan berikut berjalan terkoordinasi:

| Layanan | Peran | Catatan Operasional |
| --- | --- | --- |
| **`caddy`** (`:80` / `:443`) | Reverse Proxy, TLS Termination, & Static Server NSH Web | Menyajikan bundle statis NSH Web (`--target web`) dengan dukungan *deep-link* SPA serta meneruskan `/api/*` ke `backend:8000`. |
| **`backend`** (`:8000`) | Server HTTP REST API (Laravel Rust) | Menjalankan `migrate --force`, `storage:init`, lalu melayani `/api/v1/*` dan *health check* `/up`. |
| **`worker`** | Queue Worker Asinkron | Menjalankan `./backend queue:work --queue=mail,default --concurrency=2` untuk mengirim email notifikasi (`lettre` SMTP). |
| **`scheduler`** | Task Scheduler Terjadwal | Menjalankan `./backend schedule:work` (atau cron host `./backend schedule:run` setiap menit) untuk EOD *auto-close*, *expire*, dan anonimisasi UU PDP. |
| **`postgres`** | Basis Data PostgreSQL 16 | Penyimpanan utama relasional, sesi HTTP (`sessions`), cache lock scheduler (`cache`), dan antrean (`jobs`). |
| **External S3** *(layanan eksternal)* | Object Storage S3-Compatible | Menggunakan layanan S3-compatible eksternal yang sudah tersedia (dikonfigurasi via *env secrets* `AWS_*`) untuk logo OPD, foto tamu, dan surat permohonan. |

> [!IMPORTANT]
> Pastikan layanan **`worker`** dan **`scheduler`** selalu aktif berdampingan dengan server API **`backend`**. Tanpa `worker`, email notifikasi hanya antre di tabel `jobs`. Tanpa `scheduler`, batas jam operasional *auto-close* dan retensi UU PDP tidak dieksekusi otomatis.

---

## 2. Konfigurasi Variabel Lingkungan (`.env`)

Salin `.env.example` menjadi `.env` di host/server dan sesuaikan seluruh nilai sensitif sebelum menjalankan aplikasi di produksi.

### Variabel Wajib Produksi

```ini
APP_NAME="Batamu"
APP_ENV=production
APP_DEBUG=false
APP_URL=https://batamu.banjarmasinkota.go.id
DOCKER_APP_URL=https://batamu.banjarmasinkota.go.id

# Kunci sesi & enkripsi cookie Laravel (generate dengan `./backend key:generate --show`)
APP_KEY=base64:GANTI_DENGAN_HASIL_KEY_GENERATE

# Kunci enkripsi AES-256-GCM PII UU PDP (32-byte, lihat Bagian 3)
PII_ENCRYPTION_KEY=base64:GANTI_DENGAN_OPENSSL_RAND_BASE64_32

# Nonaktifkan seeder demo di produksi nyata!
SEED_DEMO=false

# Reverse Proxy & Keamanan Host / CORS
TRUSTED_PROXIES=10.0.0.0/8,172.16.0.0/12,192.168.0.0/16
TRUSTED_HOSTS=batamu.banjarmasinkota.go.id,*.batamu.banjarmasinkota.go.id,backend
FRONTEND_ORIGIN=https://batamu.banjarmasinkota.go.id
CORS_ALLOWED_ORIGINS=https://batamu.banjarmasinkota.go.id

# Database PostgreSQL 16 (gunakan kata sandi kuat & SSL di luar jaringan lokal)
DB_CONNECTION=postgres
DATABASE_URL=postgres://portal_tamu:KATA_SANDI_KUAT@postgres:5432/portal_tamu?sslmode=prefer
DB_MAX_CONNECTIONS=25

# Sesi & Queue Terpusat (wajib `database` atau `redis` jika multi-instance)
SESSION_DRIVER=database
SESSION_LIFETIME=120
SESSION_ENCRYPT=true
CACHE_STORE=database
QUEUE_CONNECTION=database

# Object Storage S3-Compatible Eksternal (set via env secrets produksi)
FILESYSTEM_DISK=s3
AWS_ACCESS_KEY_ID=GANTI_ACCESS_KEY_S3_EKSTERNAL
AWS_SECRET_ACCESS_KEY=GANTI_SECRET_KEY_S3_EKSTERNAL
AWS_DEFAULT_REGION=us-east-1
AWS_BUCKET=portal-tamu-uploads
# Kosongkan AWS_ENDPOINT jika memakai AWS S3 standar, atau isi URL layanan S3-compatible instansi/cloud:
AWS_ENDPOINT=https://s3.pemda.go.id
AWS_USE_PATH_STYLE_ENDPOINT=true

# SMTP Produksi Instansi (mis. Zimbra / Postfix / Relay Pemerintah)
MAIL_MAILER=smtp
MAIL_HOST=smtp.pemda.go.id
MAIL_PORT=587
MAIL_ENCRYPTION=starttls
MAIL_USERNAME=portal-tamu@pemda.go.id
MAIL_PASSWORD=KATA_SANDI_SMTP_RAHASIA
MAIL_FROM_ADDRESS=no-reply@pemda.go.id
MAIL_FROM_NAME="Batamu"

# Driver WhatsApp (masih 'stub' — aktivasi WhatsApp Cloud/gateway berada di backlog berikutnya)
WHATSAPP_DRIVER=stub

# SSO OAuth2/OIDC Banjarmasin Pintar (opsional; login lokal tetap aktif)
SSO_BP_ENABLED=false
SSO_BP_PROVIDER_NAME="Banjarmasin Pintar"
SSO_BP_ISSUER_URL=https://sso.banjarmasinkota.go.id
SSO_BP_CLIENT_ID=GANTI_CLIENT_ID_SSO
SSO_BP_CLIENT_SECRET=GANTI_CLIENT_SECRET_SSO
SSO_BP_REDIRECT_URI=https://batamu.banjarmasinkota.go.id/api/v1/auth/sso/banjarmasin-pintar/callback
SSO_BP_SCOPES="openid profile email"
SSO_BP_ALLOW_GUEST_AUTOFILL=true
```

> [!WARNING]
> - Selalu atur `APP_DEBUG=false` dan `SEED_DEMO=false` di produksi.
> - Ketika `APP_URL` menggunakan `https://`, Laravel Rust otomatis menyetel cookie sesi `Secure`.
> - Atur `TRUSTED_PROXIES` ke CIDR jaringan reverse proxy (atau `*` hanya jika kontainer `backend:8000` tidak diekspos langsung ke internet publik) agar `request.ip()` untuk *rate limiter* login/publik dan `audit_logs` membaca IP klien asli dari header `X-Forwarded-For`.

### Pembuatan `APP_KEY` & Inisialisasi Awal

```bash
# 1. Buat APP_KEY baru
./backend key:generate --show

# 2. Verifikasi koneksi bucket & hak akses S3 eksternal (opsional jika bucket dikelola tim infra)
./backend storage:init
```

---

## 3. Manajemen Kunci Enkripsi PII (`PII_ENCRYPTION_KEY`) — UU PDP

Sesuai **ADR-0003**, nomor telepon tamu (`visitor_phone_enc`) dan nomor identitas (`id_doc_number_enc`) dienkripsi menggunakan **AES-256-GCM** dengan *nonce* 96-bit acak per baris (`nonce || ciphertext || tag` disimpan sebagai `BYTEA`).

### Spesifikasi & Pembuatan Kunci
- Kunci wajib mendekode ke **tepat 32 byte (256 bit)**.
- Format yang diterima: `base64:<44-karakter-base64>`, string base64 polos 44 karakter, atau 64 digit hex.
- Buat kunci baru untuk setiap lingkungan menggunakan CSPRNG OS:

```bash
printf "PII_ENCRYPTION_KEY=base64:%s\n" "$(openssl rand -base64 32)"
```

### Kebijakan Penyimpanan & Rotasi
1. **Isolasi Lingkungan**: Dilarang keras memakai kunci contoh dev pada `.env.example` (`base64:cG9ydGFsLXRhbXUtZGV2LXBpaS1rZXktMzJieXRlcyE=`) ataupun menyamakan kunci antara `local`, `staging`, dan `production`.
2. **Hak Akses & Secret Manager**: Simpan kunci di Secret Manager (Docker Secrets, HashiCorp Vault, KMS) atau berkas `.env` dengan kepemilikan `root:appuser` dan izin `0640` / `0600`. Jangan pernah memasukkan `.env` ke repositori Git.
3. **Pencadangan Terpisah**: Simpan salinan terenkripsi *offline* kunci `PII_ENCRYPTION_KEY` pada brankas TI terpisah dari dump PostgreSQL. Tanpa kunci ini, PII yang belum melewati masa retensi tidak dapat didekripsi saat `unmask-pii`.
4. **Prosedur Rotasi Kunci**: Karena AES-256-GCM tidak memakai `APP_PREVIOUS_KEYS`, rotasi `PII_ENCRYPTION_KEY` dilakukan pada jendela pemeliharaan (*maintenance window*) dengan mendekripsi kolom `visitor_phone_enc` dan `id_doc_number_enc` menggunakan kunci lama lalu mengenkripsi ulang dengan kunci baru dalam satu transaksi sebelum mengganti konfigurasi server.

---

## 4. Jadwal Cron, Queue Worker & Scheduler UU PDP

### Daftar Tugas Terjadwal (`backend/src/console/mod.rs`)

Seluruh tugas terdaftar menggunakan `.without_overlapping()` dan `.on_one_runner()` (mengandalkan `CACHE_STORE=database` sebagai kunci terdistribusi):

| Nama Tugas | Perintah Manual | Jadwal (UTC) | Jadwal (WIB) | Fungsi Kepatuhan & Operasional |
| --- | --- | --- | --- | --- |
| `visits-auto-close-eod` | `./backend visits:auto-close-eod` | Setiap 15 menit | Setiap 15 menit | Menutup kunjungan berstatus `checked_in` yang melewati jam tutup OPD masing-masing + 60 menit menjadi `auto_closed_unreported` (*Belum Lapor Pulang*), menulis `visit_events` & `audit_logs`. |
| `visits-expire-daily` | `./backend visits:expire` | Setiap 1 jam | Setiap 1 jam | Menandai kunjungan `submitted` / `approved` yang melewati tanggal kunjungan (sesuai timezone OPD) menjadi `expired`. |
| `visits-anonymize-expired-pii` | `./backend visits:anonymize-pii` | Harian `18:00` UTC | Harian `01:00` WIB | Menganonimkan PII (`visits`, `visit_members`, `notifications`) dan menghapus foto serta surat di layanan S3 eksternal bagi kunjungan yang melampaui `agencies.pii_retention_days`, sambil mempertahankan total agregat laporan dan mencatat `audit_logs`. |

### Opsi A — Menjalankan dengan Docker Compose
Layanan `worker` dan `scheduler` di `docker-compose.yml` sudah otomatis menjalankan:
- `worker`: `./backend queue:work --queue=mail,default --concurrency=2`
- `scheduler`: `./backend schedule:work`

### Opsi B — Menjalankan di Bare-Metal / VM (`systemd` + `cron`)

1. **Cron Scheduler (1 baris setiap menit)**:
   ```cron
   * * * * * cd /srv/portal-tamu && ./backend schedule:run >> /var/log/portal-tamu-scheduler.log 2>&1
   ```
2. **Unit Systemd API & Queue Worker**:
   ```ini
   # /etc/systemd/system/portal-tamu-worker.service
   [Unit]
   Description=Batamu Queue Worker
   After=network.target postgresql.service

   [Service]
   User=appuser
   WorkingDirectory=/srv/portal-tamu
   EnvironmentFile=/srv/portal-tamu/.env
   ExecStart=/srv/portal-tamu/backend queue:work --queue=mail,default --concurrency=4
   Restart=always
   KillSignal=SIGTERM
   TimeoutStopSec=60

   [Install]
   WantedBy=multi-user.target
   ```

### Pemantauan Antrean Gagal
```bash
# Periksa daftar job email gagal
./backend queue:failed

# Coba ulang seluruh job gagal setelah memperbaiki SMTP
./backend queue:retry all
```

---

## 5. Strategi Backup & Pemulihan (PostgreSQL + External S3)

Backup wajib mencakup basis data relasional serta sinkronisasi dengan kebijakan penyimpanan/retensi layanan S3 eksternal, dan menyimpan **kunci enkripsi** secara terpisah:

1. **Backup Harian PostgreSQL 16**:
   ```bash
   STAMP=$(date +%Y%m%d_%H%M%S)
   docker exec portal-tamu-postgres pg_dump -U portal_tamu -Fc portal_tamu > /backup/pg_portal_tamu_${STAMP}.dump
   ```
2. **Backup / Replikasi Bucket S3 Eksternal (`AWS_BUCKET`)**:
   Manfaatkan fitur *versioning* / *cross-region replication* bawaan layanan S3 eksternal yang sudah ada, atau sinkronisasi berkala menggunakan klien S3 (`rclone` / `mc`):
   ```bash
   mc alias set external-s3 "$AWS_ENDPOINT" "$AWS_ACCESS_KEY_ID" "$AWS_SECRET_ACCESS_KEY"
   mc mirror --preserve "external-s3/${AWS_BUCKET}" /backup/s3-archive/
   ```
3. **Retensi Backup & Kepatuhan UU PDP**:
   - Enkripsi arsip backup (mis. `age` atau `gpg`) sebelum dikirim ke penyimpanan *off-site*.
   - Batasi umur arsip backup sesuai kebijakan retensi dokumen instansi. Apabila dilakukan pemulihan (*restore*) dari snapshot masa lalu, segera jalankan `./backend visits:anonymize-pii` agar data tamu yang sudah melewati masa retensi tetap teranonimkan.
4. **Uji Pemulihan Berkala**:
   Lakukan uji restore bulanan ke lingkungan staging (`pg_restore` + verifikasi keterbacaan objek di bucket S3 + uji decrypt `unmask-pii` memakai salinan kunci PII).

---

## 6. Reverse Proxy, TLS & Paket Deployment Produksi

Di lingkungan produksi internet/intranet, gunakan konfigurasi siap produksi yang telah disediakan di root repositori:

- [`.env.production.example`](../.env.production.example): template variabel lingkungan produksi (*fail-fast* pada kunci wajib `APP_KEY`, `PII_ENCRYPTION_KEY`, PostgreSQL, S3 eksternal, SMTP, dan opsi SSO).
- [`Caddyfile.production`](../Caddyfile.production): reverse proxy Caddy dengan TLS otomatis (Let's Encrypt via `$PUBLIC_DOMAIN` & `$ACME_EMAIL`), security headers, serta aturan CSP dan *nested-asset rewrite* yang kompatibel dengan runtime WASM NSH Web.
- [`docker-compose.prod.yml`](../docker-compose.prod.yml): orkestrasi **PostgreSQL 16 + Laravel Rust API (`backend`) + `worker` + `scheduler` + Caddy HTTPS** di jaringan internal tanpa `mailpit`/`rustfs` dan tanpa ekspos port database/API langsung ke host.

Langkah ringkas deployment produksi:

```bash
# 1. Siapkan environment produksi & isi seluruh placeholder rahasia
cp .env.production.example .env.production

# 2. Bangun bundel NSH Web terbaru
cd frontend && nsh package --target web && cd ..

# 3. Jalankan stack produksi
docker compose -f docker-compose.prod.yml --env-file .env.production up -d --build
```

Cuplikan blok utama [`Caddyfile.production`](../Caddyfile.production):

```caddyfile
batamu.banjarmasinkota.go.id {
	encode zstd gzip

	header {
		Strict-Transport-Security "max-age=31536000; includeSubDomains"
		X-Content-Type-Options "nosniff"
		Referrer-Policy "strict-origin-when-cross-origin"
		Content-Security-Policy "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' blob: data:; connect-src 'self'; frame-ancestors 'self'"
	}

	handle /api/* {
		reverse_proxy backend:8000
	}

	handle {
		root * /srv/www

		@static_file file
		handle @static_file {
			file_server
		}

		@nested_bundle_asset path_regexp nested_asset ^/.+?/((?:browser\.[^/]+/.*|facades/.*|nsh(?:-[a-z0-9]+)?\.[a-f0-9]+\.[a-z0-9]+|app\.[a-f0-9]+\.js|manifest\.webmanifest))$
		handle @nested_bundle_asset {
			rewrite * /{re.nested_asset.1}
			file_server
		}

		handle {
			try_files {path} /index.html
			file_server
		}
	}
}
```

> [!NOTE]
> Arahan `'wasm-unsafe-eval'` pada `script-src` dan `blob: data:` pada `img-src` dibutuhkan secara spesifik oleh bundle web NSH (`nsh package --target web`) untuk memuat modul `.wasm` dan menampilkan pratinjau QR/foto di peramban.

---

## 7. Referensi Akun & Data Demo Seeder (`SEED_DEMO=true`)

Seeder idempoten (`backend/database/seeders/demo.rs`) membuat **1 Portal Induk**, **2 OPD lengkap** (`diskominfo` dan `bappeda`), **7 Unit Kerja** (termasuk sub-unit berhierarki), **3 Lokasi + PIN Kiosk**, **11 akun lintas 5 peran RBAC**, serta **10 kunjungan demo** di seluruh siklus status.

Kata sandi standar seluruh akun demo: **`PortalDemo2026!`**

| Lingkup | Peran (`role`) | Email | Unit Kerja / Keterangan |
| --- | --- | --- | --- |
| Portal Induk | `super_admin` | `superadmin@portal-tamu.local` | Tata kelola OPD, Admin Awal & Audit Global (tanpa PII) |
| Portal Induk | `executive` | `pimpinan.induk@portal-tamu.local` | Dashboard agregat lintas OPD (*read-only*, tanpa PII) |
| DISKOMINFO | `agency_admin` | `admin@diskominfo.local` | Kelola master, pengaturan kop/retensi, ekspor & *unmask* PII |
| DISKOMINFO | `approver_host` | `budi.aptika@diskominfo.local` | Kabid Aplikasi Informatika (`APTIKA`) |
| DISKOMINFO | `approver_host` | `dewi.sekret@diskominfo.local` | Kasubbag Umum & TU (`UMUM`) |
| DISKOMINFO | `receptionist` | `resepsionis@diskominfo.local` | Meja Resepsionis (wajib Kartu Tamu) |
| DISKOMINFO | `executive` | `kadis@diskominfo.local` | Kepala Dinas (`DISKOMINFO`) |
| BAPPEDA | `agency_admin` | `admin@bappeda.local` | Admin OPD Bappeda (`SEKRET`) |
| BAPPEDA | `approver_host` | `reza.perencanaan@bappeda.local` | Kabid Perencanaan & Evaluasi (`PERENCANAAN`) |
| BAPPEDA | `receptionist` | `resepsionis@bappeda.local` | Meja Resepsionis (Kartu Tamu opsional) |
| BAPPEDA | `executive` | `kaban@bappeda.local` | Kepala Badan (`BAPPEDA`) |

**PIN Kiosk Lokasi Demo**:
- `DISKOMINFO` — *Lobi Gedung Utama Diskominfo*: **`123456`**
- `DISKOMINFO` — *Pos Layanan Command Center*: **`654321`**
- `BAPPEDA` — *Lobi Utama Gedung Bappeda*: **`246810`**

**Tautan Pelacakan Tiket Demo**:
- Tiket Disetujui (`DISKOMINFO`, Rombongan 3 orang): `/lacak/VST-20261211-DKI001?token=demo-token-diskominfo-approved-001`
- Tiket Usulan Jadwal Baru (`DISKOMINFO`, menunggu konfirmasi tamu): `/lacak/VST-20261211-DKI003?token=demo-token-diskominfo-rescheduled-003`
- Tiket Disetujui (`BAPPEDA`, Rombongan 3 orang): `/lacak/VST-20261211-BPD002?token=demo-token-bappeda-approved-002`

---

## 8. Fitur Fase 2 & Distribusi Native Desktop/Android

- **Survei Kepuasan Masyarakat (IKM)**: Evaluasi 9 unsur PermenPANRB No. 14/2017 tersedia pada halaman pelacakan tiket pasca `checked_out` / `auto_closed_unreported`, teragregasi di tab **Statistik & Ekspor** Admin OPD serta Portal Induk (`GET /api/v1/agency/reports/ikm`, `GET /api/v1/parent/reports/ikm`).
- **Manajemen Ruang Rapat & Protokol Tamu VIP**: Admin OPD dapat mengelola Ruang Rapat di tab **Ruang Rapat** (`GET/POST/PUT/DELETE /api/v1/agency/meeting-rooms`), sementara TU/Approver menetapkan Ruang Rapat (dengan deteksi bentrok jadwal/kapasitas) serta status & petugas Protokol VIP via `PATCH /api/v1/agency/visits/:id/protocol` yang memicu notifikasi prioritas lobi.
- **SSO Banjarmasin Pintar (OAuth2/OIDC PKCE)**: Jika `SSO_BP_ENABLED=true`, pegawai dapat masuk melalui SSO dengan auto-link NIP/email (login email/kata sandi lokal tetap tersedia), dan tamu publik opsional dapat mengisi formulir otomatis via tiket satu kali (`POST /api/v1/public/sso/autofill-consume`) tanpa mewajibkan akun.
- **Aplikasi Native Desktop & Tablet Kiosk Android**: Lihat panduan lengkap build, signing, Pengaturan Server runtime, deep-link `portaltamu://sso-callback`, dan Android Lock Task Mode di [docs/NATIVE_BUILD.md](NATIVE_BUILD.md).
