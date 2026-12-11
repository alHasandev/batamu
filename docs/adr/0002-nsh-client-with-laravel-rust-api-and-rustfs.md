# 0002 — Frontend NSH Terpisah dengan Backend Laravel Rust (API-Only) dan Object Storage S3 Eksternal

- **Status**: accepted (updated: S3 eksternal via env secrets)

Kami memilih memisahkan lapisan UI pada framework NSH (`nsh.dev`, authoring TSX + Tailwind dengan target awal Web) dari server API berbasis Laravel Rust (mode API-only tanpa Inertia/SSR) serta menggunakan **layanan Object Storage S3-compatible eksternal yang sudah ada** (dikonfigurasi melalui environment secrets `AWS_*`). Pendekatan ini dipilih dibanding monolit Inertia agar seluruh ekosistem inti berjalan di atas Rust, tidak membebani aplikasi dengan pengelolaan server object storage mandiri di produksi, sekaligus memungkinkan satu basis kode UI NSH dipakai untuk Portal Web di Fase 1 dan di-build ulang sebagai aplikasi native Tablet Kiosk (Android/iOS) di Fase 2.

## Consequences

Seluruh komunikasi antara UI NSH dan Laravel Rust berjalan melalui kontrak REST/JSON `/api/v1` dengan autentikasi cookie `HttpOnly` dan CORS terkonfigurasi eksplisit, sedangkan berkas foto wajah, logo OPD, dan surat permohonan dikelola melalui `Storage::disk("s3")` menuju endpoint S3 eksternal yang sudah tersedia (disuntikkan via `.env` secrets saat deployment; emulator S3 lokal seperti RustFS/MinIO bersifat opsional untuk pengembangan offline).
