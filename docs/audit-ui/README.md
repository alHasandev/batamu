# Audit UI Batamu

13 Desember 2026 · NSH Web · Chrome lokal · PostgreSQL terisolasi

[Buka galeri sebelum dan sesudah](index.html) di peramban. Pilih halaman dan lebar layar untuk membandingkan 55 pasang gambar. Setiap gambar merekam area awal setinggi 850 piksel. Jumlah kunjungan dan notifikasi dapat berbeda karena satu kunjungan simulasi diproses selama audit.

## Navigasi dan akun

Tiga tab publik mendukung tombol panah kiri dan kanan. Saat kiosk aktif, navigasi publik disembunyikan. Tombol Masuk membawa pengguna ke formulir dengan [ringkasan peran yang bisa dilipat](nav-login.png).

[Menu pegawai Admin OPD](nav-menu.png) memuat tiga tujuan dan menutup setelah salah satunya dipilih. Peran dengan satu tujuan tetap mendapat akses langsung. [Menu profil](nav-profile.png) menampilkan identitas, peran, OPD, Ubah Kata Sandi, dan Keluar. Lonceng dan tombol muat ulang memiliki label aksesibilitas.

Chrome memverifikasi pembukaan profil dengan Enter, perpindahan fokus ke Ubah Kata Sandi dengan Tab, penutupan dengan Escape atau klik di luar, serta keluar dari akun demo. Posisi popover diuji pada kelima lebar layar.

## Hasil utama

| Tampilan | Temuan dan perubahan |
| --- | --- |
| Beranda | Pada 360 px, pencarian semula berada di bawah pengantar dan pelacakan. Kini pencarian, jumlah hasil dan tombol pengajuan pertama terlihat tanpa menggulir. Respons lama tidak mengganti hasil pencarian baru. |
| Pengajuan | Tombol unggah melewati layar kecil. Format dan batas ukuran sekarang berada di atas tombol. Pilihan ruang dan tuan rumah memiliki petunjuk lebih pendek. |
| Masuk | Formulir berada di tengah dan informasi peran dapat dibuka di bawahnya. Pengiriman kosong memunculkan pesan wajib isi. |
| Pelacakan | Kode dan token punya ruang masing-masing. Enter mengirim pencarian. Nama anggota rombongan dapat turun baris di samping status. |
| Kiosk | Header tanpa navigasi pegawai, status kunci dan PIN diperiksa. Baris status dapat membungkus. |
| Administrator induk | Nama OPD panjang dan ID sasaran audit sebelumnya keluar layar. Nama berbagi ruang dengan status, ID tampil pada baris terpisah. Kegagalan laporan, daftar dan audit ditampilkan per bagian. |
| Administrator OPD | Indikator tab menimpa beberapa baris. Tab aktif sekarang memiliki latar sendiri. Tombol ekspor, nama unit, ruang dan pengaturan dapat membungkus. |
| Resepsionis | Pemindai, pencatatan tamu langsung dan filter ditata ulang pada layar kecil. Kegagalan daftar dibedakan dari hasil kosong. |
| Tuan rumah | Pencarian memiliki label. Kode dan status dapat turun baris. Detail lama disembunyikan ketika antrean dimuat ulang. |
| Pimpinan OPD dan induk | Pimpinan OPD langsung melihat laporan tanpa tab tunggal. Pimpinan induk memperoleh judul pemantauan dan label daftar OPD sesuai aksesnya. |

Navigasi, kartu, label, warna status, tombol, pemilih, tanda centang dan kontrol tutup menggunakan komponen NSH yang sama. Target tinggi tombol dan tab 44 px. Kontrak API dan izin backend tidak diubah.

## Verifikasi

- Seeder bawaan menghasilkan 11 akun, dua OPD dan 10 kunjungan awal. Lima peran diverifikasi melalui sesi lokal, termasuk dua lingkup executive. Lihat [daftar akun demo](../OPERATIONS.md#7-referensi-akun--data-demo-seeder-seed_demotrue).
- Chrome memeriksa 360, 390, 768, 1024 dan 1440 px pada 11 tampilan utama serta 16 keadaan tambahan. Cakupan tambahan meliputi direktori dan audit induk, tab administrasi OPD, dialog tambah OPD dan unit, penolakan, notifikasi, tamu langsung dan ubah kata sandi. Tidak ditemukan elemen terukur melewati batas horizontal atau tombol dan tab dengan tinggi di bawah 44 px pada pemeriksaan akhir.
- Keyboard di beranda diuji dengan Tab sampai kolom pencarian, lalu BAPPEDA dan Enter. Hasil berkurang dari dua OPD menjadi satu. Escape diuji di dialog. Pengiriman login kosong menampilkan kesalahan. Respons tertunda, HTTP 503, daftar kosong, dan pemulihan dengan dua OPD diuji pada direktori.
- API lokal memproses permohonan individu Diskominfo dengan respons 201, persetujuan tuan rumah 200, check-in dengan kartu 200 dan check-out 200. Status akhir checked_out. Pengujian antarmuka NSH memakai respons simulasi untuk alur terpisah, termasuk rombongan, unggah, persetujuan dan kiosk.
- Dari frontend, nsh check, nsh package --target web dan 10 tes nsh test lulus. Dari backend, 59 tes cargo test --offline lulus pada database pengujian terpisah. git diff --check lulus.

## Batas pemeriksaan

Galeri merekam tampilan awal, bukan seluruh isi gulir. Pemeriksaan posisi meliputi elemen yang dirender pada skenario di atas. Variasi data lain, semua kombinasi dialog, pembaca layar dan perangkat sentuh fisik belum diuji. Pengujian tidak menggunakan layanan produksi, pengiriman email nyata atau SSO eksternal.
