# 0003 — Enkripsi, Masking, Audit Unmask, dan Anonimisasi Otomatis untuk Kepatuhan UU PDP

- **Status**: accepted

Untuk mematuhi UU No. 27 Tahun 2022 tentang Perlindungan Data Pribadi (UU PDP) tanpa bergantung pada integrasi Dukcapil atau OCR KTP, nomor identitas dan nomor telepon tamu dienkripsi dengan AES-256-GCM di lapisan aplikasi sementara nilai ter-*masking* disimpan terpisah untuk kebutuhan tampilan harian. Setiap pembukaan data identitas utuh (*unmask*) hanya diizinkan bagi `agency_admin` dan wajib dicatat ke `audit_logs`, lalu seluruh PII beserta berkas lampiran pada object storage S3 eksternal (`Storage::disk("s3")`) dianonimkan otomatis oleh job terjadwal setelah melewati `pii_retention_days` OPD (default 365 hari) tanpa menghapus metrik agregat kunjungan.

## Consequences

Pengelolaan kunci enkripsi (`PII_ENCRYPTION_KEY`) menjadi kritikal untuk operasional; pencarian langsung di database berdasarkan NIK/HP penuh digantikan oleh Kode Kunjungan, nama, atau instansi asal, dan laporan historis yang melewati masa retensi tetap akurat secara kuantitatif meski identitas individunya telah dianonimkan.
