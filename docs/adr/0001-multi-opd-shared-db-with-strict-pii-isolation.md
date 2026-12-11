# 0001 — Satu Database Bersama untuk Multi-OPD dengan Isolasi Ketat PII

- **Status**: accepted

Kami memilih menyimpan seluruh data OPD dalam satu database PostgreSQL bersama yang dipartisi secara logis melalui kolom wajib `agency_id` dan dijaga oleh middleware `AgencyScope` serta policy otorisasi di setiap query, alih-alih membuat database atau skema terpisah per OPD. Keputusan ini menjaga efisiensi operasional, migrasi skema tunggal, dan agregasi analitik lintas OPD di Portal Induk, sambil tetap memblokir keras akses peran tingkat Portal Induk (`super_admin` dan `executive` induk) terhadap endpoint maupun data PII tamu mentah.

## Consequences

Setiap tabel operasional OPD wajib menyertakan `agency_id` beserta indeks komposit yang diawali `agency_id`, dan seluruh pengujian integrasi harus memverifikasi bahwa akses lintas OPD selalu ditolak (`403`/`404`).
