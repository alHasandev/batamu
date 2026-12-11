# 0004 — Akses Tamu Tanpa Akun (Guest-First) dengan Token Pelacakan Ter-hash

- **Status**: accepted

Tamu publik dapat mengajukan permohonan kunjungan dan memantau statusnya tanpa membuat akun atau kata sandi melalui kombinasi Kode Kunjungan dan token pelacakan rahasia berentropi tinggi yang hanya disimpan dalam bentuk hash SHA-256 di database. Keputusan ini menghindari friksi pendaftaran akun bagi masyarakat umum maupun tamu dinas lintas instansi, sekaligus mencegah serangan enumerasi yang mungkin terjadi jika tautan pelacakan hanya mengandalkan Kode Kunjungan pendek.

## Consequences

Tamu yang kehilangan tautan pelacakan tidak dapat mengakses detail kunjungan maupun Tiket Kunjungan hanya dengan menebak Kode Kunjungan; pemulihan tautan dilakukan melalui pengiriman ulang ke email/kanal terdaftar atau verifikasi langsung di meja resepsionis.
