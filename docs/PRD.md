# Product Requirements Document (PRD) — Portal Tamu Digital / Layanan Kunjungan Digital Multi-OPD

- **Versi**: 1.0 (Fase 1 MVP)
- **Tanggal**: 10 Desember 2026
- **Status**: Disetujui untuk Implementasi
- **Referensi Kosakata**: [GLOSSARY.md](../GLOSSARY.md)

---

## 1. Latar Belakang & Masalah

Di banyak instansi pemerintahan daerah maupun pusat, pencatatan tamu masih dilakukan menggunakan buku tamu kertas atau aplikasi terpisah per Organisasi Perangkat Daerah (OPD) yang tidak seragam. Hal ini menimbulkan sejumlah masalah:

1. **Tidak ada prapendaftaran & kepastian jadwal**: Tamu atau rombongan kunjungan kerja (studi banding, koordinasi dinas) datang tanpa konfirmasi ketersediaan **Tuan Rumah** dan tanpa lampiran surat yang terarsip rapi.
2. **Antrean & pencatatan lambat di lobi**: Resepsionis atau satpam mencatat ulang data secara manual, rawan salah ketik, dan tidak memiliki mekanisme validasi cepat saat tamu datang kembali atau pulang.
3. **Risiko privasi data pribadi (UU PDP)**: Buku tamu terbuka di meja resepsionis mengekspos nomor telepon dan nomor identitas (KTP/SIM/Paspor) tamu kepada publik tanpa persetujuan (*consent*), tanpa *masking*, dan tanpa batas retensi.
4. **Minim visibilitas lintas OPD**: Pimpinan daerah atau instansi induk kesulitan melihat statistik kunjungan secara agregat tanpa mengakses data pribadi tamu di masing-masing OPD.

---

## 2. Visi, Tujuan & Metrik Keberhasilan

### Visi
Menyediakan platform **Portal Tamu Digital** terpadu untuk lingkungan pemerintahan yang tertib administrasi, ramah bagi tamu publik maupun lobi/resepsionis, terisolasi per OPD, dan patuh terhadap prinsip perlindungan data pribadi (UU No. 27 Tahun 2022).

### Tujuan Fase 1 (MVP Siap Produksi)
1. Menyatukan akses publik **Portal Induk** untuk banyak **OPD** dengan isolasi data pribadi yang ketat per OPD.
2. Mendukung penuh dua jalur kehadiran utama: **Kunjungan Terjadwal** (individu & rombongan) dan **Tamu Langsung** (*walk-in*).
3. Menyediakan operasional lobi yang cepat melalui **Meja Resepsionis** dan **Mode Kiosk Mandiri**.
4. Menjamin kepatuhan UU PDP melalui persetujuan eksplisit, enkripsi & *masking* PII, audit akses *unmask*, dan anonimisasi otomatis.
5. Menyediakan pelaporan siap pakai (CSV, Excel XLSX, dan PDF Rekap berkop OPD).

### Indikator Keberhasilan
- Waktu pendaftaran **Tamu Langsung** di Kiosk/Resepsionis $\le 45$ detik.
- Waktu check-in tamu terjadwal dengan scan QR / Kode Kunjungan $\le 10$ detik.
- $0$ kebocoran data PII lintas OPD pada pengujian isolasi dan pengujian akses Portal Induk.
- $100\%$ aksi *unmask* PII tercatat di *Audit Log*.

---

## 3. Ruang Lingkup Produk

### 3.1 Dalam Cakupan Fase 1 (In-Scope)
- **Model Multi-OPD Terpusat**: Beranda Portal Induk + tautan langsung per OPD (`/opd/{slug}`), isolasi data operasional dan PII ketat per OPD.
- **Kunjungan Terjadwal (Individu & Rombongan)**:
  - Formulir publik *guest-first* tanpa wajib akun.
  - Pemilihan tanggal & jam dalam jam operasional OPD (disertai peringatan non-blocking jika jadwal Tuan Rumah beririsan).
  - Lampiran surat permohonan/surat tugas (opsional untuk individu, dapat diwajibkan per OPD untuk rombongan).
  - Daftar anggota rombongan opsional atau estimasi jumlah hadir di awal, lalu konfirmasi jumlah hadir aktual saat check-in dengan 1 **Tiket Kunjungan** QR bersama.
  - Persetujuan 1 tahap fleksibel (TU/Operator Unit atau Tuan Rumah langsung): **Setujui**, **Tolak (wajib alasan)**, **Jadwalkan Ulang**, dan **Delegasikan**.
- **Pelacakan & Tiket Kunjungan**:
  - Kode Kunjungan unik + tautan pelacakan rahasia (*signed tracking token* ter-hash).
  - Unduh/tampilkan **Tiket Kunjungan** (QR Code) setelah disetujui, serta aksi konfirmasi jadwal ulang atau pembatalan.
- **Tamu Langsung (*Walk-in*) & Operasional Lobi**:
  - Pencatatan oleh **Resepsionis/Satpam** atau secara mandiri oleh tamu di **Mode Kiosk Mandiri** (terkunci ke 1 Lokasi OPD lewat PIN).
  - Notifikasi otomatis ke TU/Tuan Rumah saat tamu *walk-in* tercatat/hadir.
  - Pencatatan nomor **Kartu Tamu** fisik saat check-in (dapat diaktifkan/nonaktifkan per OPD).
  - Check-out oleh Resepsionis/Kiosk + *auto-close* otomatis di akhir hari kerja dengan status `Belum Lapor Pulang`.
- **Kepatuhan Privasi (UU PDP)**:
  - Kotak centang persetujuan privasi (*consent*) wajib di formulir publik & Kiosk.
  - Dukungan jenis identitas KTP/SIM/Paspor/Kartu Pegawai secara opsional.
  - Enkripsi AES-256-GCM untuk nomor identitas & nomor HP, serta tampilan ter-*masking* di UI operasional.
  - Aksi *unmask* PII hanya untuk Admin OPD dan wajib tercatat di `audit_logs`.
  - Penjadwalan anonimisasi otomatis setelah melewati `pii_retention_days` (default 365 hari, dapat dikonfigurasi per OPD) yang juga menghapus foto & lampiran di object storage S3 eksternal.
- **Laporan & Dashboard**:
  - Dashboard KPI OPD & ekspor **CSV**, **Excel (XLSX)**, dan **PDF Rekap/Buku Tamu berkop OPD**.
  - Dashboard Portal Induk lintas OPD (hanya agregat & statistik, tanpa PII mentah) + penampil Audit Log global.
- **Notifikasi Fase 1**: Email (SMTP) + In-App real-time/polling, dengan arsitektur driver siap plug-in WhatsApp Gateway.

### 3.2 Peta Jalan Fase 2 (Roadmap)
- Integrasi **WhatsApp Gateway** aktif sebagai kanal pengiriman tiket & notifikasi.
- **Survei Kepuasan Masyarakat / Indeks Kepuasan Masyarakat (IKM)** pasca check-out.
- Integrasi **SSO / OIDC Pemda** (misal Keycloak / NIP SSO) di samping login lokal.
- Build **Native Tablet Kiosk (Android/iOS)** dengan kamera native NSH (`nsh-extra`).
- Manajemen **Ruang Rapat** & protokol khusus **Tamu VIP**.

### 3.3 Eksplisit Di Luar Cakupan (Out-of-Scope)
- Sistem antrean loket layanan publik / Mal Pelayanan Publik (MPP) / perizinan.
- Integrasi langsung API Dukcapil atau mesin OCR KTP otomatis.
- Penerbitan kartu akses elektronik (RFID/NFC) terintegrasi pintu putar (*turnstile*).

---

## 4. Persona & Peran Pengguna (RBAC)

| Peran / Aktor | Deskripsi | Hak Akses Utama |
| --- | --- | --- |
| **Tamu Publik** (*guest*) | Masyarakat, rekanan, atau tamu dinas dari instansi lain | Daftar kunjungan terjadwal/walk-in, lacak status via token rahasia, unduh Tiket Kunjungan |
| **Mode Kiosk** (`kiosk`) | Perangkat tablet di lobi OPD (dibuka dengan PIN Lokasi) | Daftar *walk-in* mandiri, scan QR / input Kode Kunjungan untuk check-in/out |
| **Super Admin Induk** (`super_admin`) | Pengelola Portal Induk tingkat Pemda/Instansi Induk | CRUD OPD, buat akun Admin OPD awal, pantau statistik agregat & Audit Log global (**tanpa akses PII mentah**) |
| **Admin OPD** (`agency_admin`) | Pengelola sistem di 1 OPD | Kelola Unit Kerja, Lokasi (+ PIN Kiosk), Pegawai, Pengaturan OPD (kop, jam kerja, retensi), seluruh kunjungan OPD, *unmask* PII (tercatat audit), ekspor laporan |
| **TU / Approver & Tuan Rumah** (`approver_host`) | Staf Tata Usaha, operator unit, atau pejabat tujuan di 1 OPD | Setujui, tolak, jadwalkan ulang, delegasikan permohonan; pantau jadwal kunjungan |
| **Resepsionis / Satpam** (`receptionist`) | Petugas lobi/pos jaga di 1 OPD | Scan QR / cari Kode Kunjungan, catat *walk-in*, konfirmasi jumlah rombongan, catat Kartu Tamu, check-in & check-out |
| **Pimpinan** (`executive`) | Pimpinan daerah (Portal Induk) atau Kepala OPD | Lihat dashboard analitik & unduh laporan rekap (*read-only*, **tanpa PII mentah**) |

---

## 5. Kebutuhan Fungsional & Kriteria Penerimaan

### F1 — Direktori Portal Induk & Halaman OPD
- **Cerita Pengguna**: Sebagai Tamu, saya dapat membuka beranda Portal Induk untuk mencari dan memilih OPD tujuan, atau langsung mengakses URL `/opd/{slug}`.
- **Kriteria Penerimaan**:
  - Beranda menampilkan daftar OPD aktif beserta logo, nama singkat, dan status layanan.
  - Halaman `/opd/{slug}` menampilkan profil OPD, daftar Lokasi, jam operasional, serta tombol **Ajukan Kunjungan** dan **Lacak Kunjungan**.

### F2 — Pengajuan Kunjungan Terjadwal (Individu & Rombongan)
- **Cerita Pengguna**: Sebagai Tamu (atau Ketua Rombongan), saya dapat mengajukan permohonan kunjungan tanpa membuat akun.
- **Kriteria Penerimaan**:
  - Pengguna memilih jenis kunjungan (`Individu` atau `Rombongan`), Unit Kerja, Tuan Rumah (opsional jika ditujukan ke Unit Kerja), Lokasi, tanggal, jam mulai & selesai, dan mengisi data Tamu.
  - Jika memilih `Rombongan`, pengguna mengisi estimasi jumlah tamu dan dapat menambahkan daftar nama/jabatan anggota secara opsional; jika pengaturan OPD mewajibkan surat untuk rombongan, lampiran surat (PDF/JPG/PNG maks 5 MB) wajib diunggah.
  - Sistem menampilkan peringatan non-blocking bila jam yang dipilih berada di luar jam operasional atau beririsan dengan kunjungan terjadwal lain pada Tuan Rumah yang sama.
  - Formulir tidak dapat dikirim sebelum kotak centang persetujuan privasi UU PDP dicentang.
  - Setelah berhasil, sistem menampilkan Kode Kunjungan dan tautan pelacakan rahasia, serta mengirim salinannya melalui email (jika email diisi).

### F3 — Pelacakan Status & Tiket Kunjungan
- **Cerita Pengguna**: Sebagai Tamu, saya ingin memantau status permohonan dan mendapatkan QR Code setelah disetujui.
- **Kriteria Penerimaan**:
  - Akses ke `/lacak/{kode}?token={rahasia}` hanya valid jika hash token cocok dengan `tracking_token_hash` di database.
  - Jika status `submitted` atau `rescheduled`, Tamu dapat membatalkan atau mengonfirmasi usulan jadwal ulang.
  - Jika status `approved`, halaman menampilkan **Tiket Kunjungan** berisi QR Code, Kode Kunjungan, ringkasan jadwal, OPD, Unit Kerja, Lokasi, dan tombol cetak/simpan.

### F4 — Persetujuan 1 Tahap Fleksibel
- **Cerita Pengguna**: Sebagai TU/Approver atau Tuan Rumah, saya dapat meninjau surat permohonan dan mengambil keputusan atas permohonan kunjungan ke OPD saya.
- **Kriteria Penerimaan**:
  - Pengguna dapat melihat daftar permohonan `submitted` di OPD-nya, mempratinjau lampiran surat, dan memilih: **Setujui**, **Tolak** (alasan wajib diisi), **Jadwalkan Ulang** (waktu baru wajib diisi), atau **Delegasikan** (pilih Unit Kerja/Tuan Rumah lain di OPD yang sama).
  - Setiap aksi mencatat entri baru di `visit_events` dan mengirim notifikasi ke pemohon/Tuan Rumah terkait.

### F5 — Operasional Lobi (Resepsionis, Kiosk, Walk-in, Check-in/Out & Auto-Close)
- **Cerita Pengguna**: Sebagai Resepsionis/Satpam atau Tamu di Kiosk, proses check-in, pencatatan *walk-in*, dan check-out harus cepat dan akurat.
- **Kriteria Penerimaan**:
  - Layar Resepsionis mendukung input langsung dari USB/HID QR Scanner maupun ketik Kode Kunjungan.
  - Saat check-in kunjungan `approved`, petugas mengonfirmasi jumlah hadir aktual (untuk rombongan) dan mengisi nomor **Kartu Tamu** (jika diaktifkan pada OPD tersebut).
  - Tamu *walk-in* dapat dicatat oleh Resepsionis atau langsung melalui **Mode Kiosk** (setelah lokasi dibuka dengan PIN Lokasi); status langsung menjadi `checked_in` dan memicu notifikasi ke TU/Tuan Rumah.
  - Pada target Web Fase 1, pengambilan foto di lobi mendukung unggah/tangkap kamera browser fallback tanpa mewajibkan `nsh-extra`.
  - Job akhir hari menutup otomatis seluruh kunjungan yang masih berstatus `checked_in` melewati jam tutup OPD + 60 menit menjadi `auto_closed_unreported` (*Belum Lapor Pulang*).

### F6 — Privasi UU PDP, Isolasi Data & Audit Log
- **Cerita Pengguna**: Sebagai Admin OPD dan Super Admin Induk, kami memastikan data pribadi tamu terlindungi, terisolasi per OPD, dan diaudit.
- **Kriteria Penerimaan**:
  - Nomor identitas dan nomor HP dienkripsi AES-256-GCM sebelum disimpan dan ditampilkan ter-*masking* di seluruh daftar operasional.
  - Hanya `agency_admin` dari OPD pemilik kunjungan yang dapat memanggil aksi `unmask-pii`, dan setiap pemanggilan wajib menulis `audit_logs`.
  - Pengguna dari OPD A selalu menerima `403`/`404` bila mencoba mengakses kunjungan/master OPD B.
  - Peran `super_admin` dan `executive` Induk tidak pernah menerima data PII mentah dari API.
  - Job harian anonimisasi menghapus PII & berkas di object storage S3 eksternal yang melebihi `pii_retention_days` OPD tanpa mengubah hitungan statistik agregat.

### F7 — Pelaporan, Ekspor & Analitik
- **Cerita Pengguna**: Sebagai Admin OPD atau Pimpinan, saya membutuhkan laporan kunjungan resmi dan dashboard ringkas.
- **Kriteria Penerimaan**:
  - Admin OPD dan Pimpinan OPD dapat mengunduh laporan periode tertentu dalam format **CSV**, **Excel (XLSX)**, dan **PDF Rekap/Buku Tamu berkop OPD** (menggunakan `letterhead_json` dan logo OPD).
  - Portal Induk menampilkan dashboard agregat lintas OPD (total kunjungan per OPD, rasio Terjadwal vs *Walk-in*, jumlah *Belum Lapor Pulang*, tingkat persetujuan) dan tabel Audit Log global yang dapat difilter.

---

## 6. Kebutuhan Non-Fungsional

1. **Keamanan & Autentikasi**: Kata sandi di-hash dengan Argon2id; sesi web menggunakan cookie `HttpOnly; SameSite=Lax` (+ `Secure` di HTTPS) dengan proteksi CSRF dan pembatasan laju (*rate limiting*) pada login, endpoint publik, dan unlock PIN Kiosk.
2. **Auditabilitas**: Setiap perubahan status kunjungan tercatat di `visit_events`; setiap aksi administratif sensitif (CRUD OPD/user, *unmask* PII, ekspor laporan, anonimisasi otomatis) tercatat di `audit_logs`.
3. **Kinerja & Skala**: Target waktu respons API P95 $< 200$ ms untuk query daftar/check-in dengan dukungan indeks komposit berawalan `agency_id`.
4. **Ketersediaan & Recovery**: Seluruh layanan inti aplikasi dikemas dalam kontainer Docker dengan volume persisten untuk PostgreSQL, sementara penyimpanan berkas memanfaatkan layanan object storage S3-compatible eksternal yang terkonfigurasi melalui *env secrets*.
5. **Aksesibilitas & Bahasa**: UI menggunakan Bahasa Indonesia baku sesuai [GLOSSARY.md](../GLOSSARY.md) dengan struktur kamus i18n (`src/i18n/id.ts`), kontras tinggi, dan ukuran target sentuh minimal 44px pada Mode Kiosk.
