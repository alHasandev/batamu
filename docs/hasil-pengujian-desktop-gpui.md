# Hasil pengujian desktop Batamu GPUI

Pengujian membandingkan prototipe Portal Publik satu halaman (Rust dan GPUI 0.2.2)
dengan dua versi NSH. Prototipe menggunakan direktori simulasi offline dan
mengompilasi shader saat runtime. Aksi server, autentikasi, dan kiosk hanya
menampilkan pesan lokal.

## Pengukuran lokal Apple M4

Tiga kali peluncuran bergantian, jendela 1280 × 800 di latar depan.
Waktu dihitung sejak proses dijalankan hingga CoreGraphics mendeteksi jendela
di layar selebar lebih dari 900 poin. Ini tidak mengukur kesiapan interaksi.
RSS dan CPU proses UI diambil dengan ps sebanyak enam kali per peluncuran
dengan interval 400 ms setelah jeda 1,5 detik. Setiap angka memori dan CPU
adalah rata-rata satu peluncuran.

| Versi | Jendela (ms) | RSS (MiB) | CPU (%) |
|---|---|---|---|
| Rust release | 650, 278, 171 | 93.9, 94.1, 94.2 | 0.75, 0.72, 0.73 |
| NSH macos | 306, 304, 298 | 129.2, 129.3, 129.6 | 0.13, 0.13, 0.12 |
| NSH gpui | 403, 378, 375 | 131.5, 131.2, 131.6 | 0.07, 0.13, 0.12 |

Rust menjalankan binary rilis satu halaman, NSH menjalankan aplikasi TSX
lengkap melalui nsh run dengan API lokal tidak tersedia. Waktu NSH termasuk
startup CLI dan bundling, RSS hanya mencakup host. Perbedaan ini membatasi
kesimpulan tentang pengaruh renderer.
