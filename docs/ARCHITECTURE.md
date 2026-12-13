# Arsitektur Teknis — Portal Tamu Digital Multi-OPD

Dokumen ini menjelaskan batasan arsitektural, aliran keamanan, dan konvensi teknis di balik implementasi [IMPLEMENTATION_PLAN.md](./IMPLEMENTATION_PLAN.md).

---

## 1. Struktur Monorepo

```text
portal-tamu-digital/
├── GLOSSARY.md                     # Kosakata domain kanonis (tanpa detail teknis)
├── README.md                       # Panduan ringkas & quickstart
├── TODO.md                         # Checklist pengerjaan Milestone 0–5 & Fase 2
├── docker-compose.yml              # PostgreSQL 16, Mailpit (dev), Backend, Worker, Scheduler, Caddy (S3 eksternal via env secrets)
├── Caddyfile                       # Static NSH web + reverse proxy /api/*
├── .env.example                    # Template variabel lingkungan
├── docs/
│   ├── PRD.md                      # Product Requirements Document
│   ├── IMPLEMENTATION_PLAN.md      # Rencana implementasi menyeluruh
│   ├── ARCHITECTURE.md             # Dokumen arsitektur teknis ini
│   └── adr/                        # Architecture Decision Records (0001–0004)
├── backend/                        # Laravel Rust (API-only)
└── frontend/                       # NSH (nsh.dev — TSX + Tailwind)
```

---

## 2. Isolasi Data Multi-OPD (`AgencyScope`)

Mengacu pada [ADR-0001](./adr/0001-multi-opd-shared-db-with-strict-pii-isolation.md):
- Seluruh tabel operasional OPD (`departments`, `locations`, `users` operasional, `visits`, `visit_members`, `visit_events`, `notifications`) memiliki kolom `agency_id UUID NOT NULL`.
- Middleware `AgencyScope` membaca `agency_id` dari pengguna terautentikasi (atau sesi Kiosk yang telah di-unlock dengan PIN Lokasi) dan menyuntikkannya ke konteks request.
- Seluruh query di controller/repository **wajib** menyertakan predikat `WHERE agency_id = $scoped_agency_id`. Mengakses UUID kunjungan milik OPD lain harus menghasilkan `404` atau `403`.
- Endpoint `/api/v1/parent/*` hanya dapat diakses `super_admin` dan `executive` (dengan `agency_id IS NULL`) dan hanya menjalankan query agregasi (`COUNT`, `GROUP BY`, `DATE_TRUNC`) serta membaca `audit_logs` tanpa kolom PII mentah.

---

## 3. Keamanan PII & Kepatuhan UU PDP

Mengacu pada [ADR-0003](./adr/0003-uu-pdp-encryption-masking-and-auto-anonymization.md):
1. **Persetujuan (*Consent*)**: Endpoint pendaftaran publik dan *walk-in* Kiosk menolak payload apabila `privacy_consent_accepted != true`. Sistem mencatat `privacy_consent_at` dan `privacy_policy_version`.
2. **Enkripsi & Masking**:
   - Nomor identitas (`id_doc_number`) dan nomor HP (`visitor_phone`) dienkripsi memakai **AES-256-GCM** dengan kunci simetris `PII_ENCRYPTION_KEY` (32-byte) dan *nonce* 96-bit acak per kolom per baris (`nonce || ciphertext || tag` disimpan sebagai `BYTEA`).
   - Nilai ter-*masking* (`visitor_phone_masked`, `id_doc_number_masked`) dihitung saat penulisan untuk ditampilkan langsung tanpa perlu mendekripsi `BYTEA` pada query daftar.
3. **Unmask Ber-Audit**:
   - Hanya `agency_admin` pada OPD yang sama yang dapat memanggil `POST /api/v1/agency/visits/{id}/unmask-pii`.
   - Handler wajib menulis baris ke `audit_logs` (`action = 'visit.pii_unmasked'`) dalam transaksi atau sebelum mengembalikan plaintext.
4. **Anonimisasi Otomatis Terjadwal**:
   - Scheduler harian memeriksa kunjungan di luar masa retensi (`created_at < NOW() - (agencies.pii_retention_days || ' days')::interval`) yang `anonymized_at IS NULL`.
   - Untuk setiap baris kandidat:
     - Hapus objek `photo_object_key` dan `letter_object_key` di layanan S3 eksternal (`Storage::disk("s3")`).
     - Ganti `visitor_name` menjadi `"Tamu Teranonimkan"`, kosongkan `visitor_phone_enc`, `visitor_phone_masked`, `visitor_email`, `id_doc_number_enc`, `id_doc_number_masked`, `photo_object_key`, `letter_object_key`, serta nama anggota di `visit_members`.
     - Isi `anonymized_at = NOW()`.
     - Pertahankan `agency_id`, `department_id`, `visit_kind`, `party_type`, `status`, `actual_guest_count`, dan stempel waktu sehingga laporan agregat tetap utuh.

---

## 4. Akses Tamu Tanpa Akun (*Guest-First*)

Mengacu pada [ADR-0004](./adr/0004-guest-first-signed-tracking-tokens.md):
- Saat pendaftaran publik berhasil, backend menghasilkan:
  - `visit_code`: kode unik `BJM-YYYYMMNNNN`, misalnya `BJM-2026120042`. PostgreSQL mengalokasikan urutan 0001–9999 lintas OPD setiap bulan berdasarkan waktu Asia/Makassar.
  - `tracking_token`: token acak CSPRNG 32-byte di-encode URL-safe base64.
- Hanya `SHA-256(tracking_token)` yang disimpan pada `visits.tracking_token_hash`.
- Tautan pelacakan `/lacak/{visit_code}?token={tracking_token}` hanya sah apabila hash token cocok dengan `tracking_token_hash` secara *constant-time*.

---

## 5. Object Storage S3 Eksternal (`Storage::disk("s3")`)

- **Konfigurasi**: Menggunakan layanan S3-compatible eksternal yang sudah tersedia dan disuntikkan via *environment secrets* (`AWS_ENDPOINT`, `AWS_BUCKET`, `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, `AWS_DEFAULT_REGION`, `AWS_USE_PATH_STYLE_ENDPOINT`). Tidak perlu men-deploy container object storage baru di dalam stack aplikasi produksi (emulator lokal seperti RustFS/MinIO hanya bersifat opsional via profil pengembangan bila belum terhubung ke S3 eksternal).
- **Struktur Prefix Key**:
  - `agencies/{agency_id}/branding/logo.{ext}` — logo OPD (kop surat & kartu direktori).
  - `agencies/{agency_id}/visits/{visit_id}/letter.{ext}` — surat permohonan/surat tugas (PDF/JPG/PNG, maks 5 MB).
  - `agencies/{agency_id}/visits/{visit_id}/photo.{ext}` — foto tamu opsional (JPG/PNG, maks 2 MB).
- **Akses Berkas**: Berkas privat (foto & surat) **tidak** dibuat publik di bucket; backend memverifikasi hak akses (`AgencyScope` / `#[policy]`) lalu meneruskan unduhan terproteksi atau *presigned URL* berdurasi singkat.

---

## 6. Strategi Target Web & Native-Ready pada NSH (`nsh.dev`)

Mengacu pada [ADR-0002](./adr/0002-nsh-client-with-laravel-rust-api-and-rustfs.md):
- Kode UI ditulis dalam TSX + Tailwind menggunakan primitif NSH (`View`, `Text`, sinyal reaktif, layout adaptif).
- Pada **Fase 1 (`--target web`)**, NSH mengompilasi TSX menjadi bundle web statis yang dilayani oleh Caddy bersama reverse proxy `/api/*`.
- **Fallback Lobi Desktop/Browser**:
  - Pemindai QR fisik di meja resepsionis umumnya bekerja sebagai *keyboard wedge* (USB/HID) yang mengetikkan payload QR ke kolom input aktif lalu mengirim `Enter`.
  - Karena modul kamera `nsh-extra` berfokus pada target mobile native, halaman Resepsionis dan Kiosk Web memprioritaskan input fokus cepat untuk scanner USB/HID + tombol input Kode Kunjungan manual, serta unggah/tangkap foto web fallback—sementara abstraksi `src/platform/scanner.ts` disiapkan agar pada Fase 2 (`--target android` / `--target ios`) dapat memanggil `Camera` / `Scanner` native tanpa mengubah logika bisnis halaman.
