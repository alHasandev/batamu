# Portal Tamu Digital Multi-OPD

Kosakata domain kanonis untuk sistem Portal Tamu Digital / Layanan Kunjungan Digital lintas Organisasi Perangkat Daerah (OPD) di lingkungan pemerintahan.

## Language

**Portal Induk** (`parent_portal`):
Tingkat pemerintah daerah atau instansi induk yang mengelola daftar OPD, akun admin awal, serta memantau statistik kunjungan agregat dan jejak audit lintas instansi.
_Avoid_: Super Tenant, Pusat, Master Tenant

**OPD** (`agency`):
Organisasi Perangkat Daerah atau instansi mandiri di bawah Portal Induk yang memiliki struktur organisasi, kebijakan layanan, dan data kunjungan terisolasi.
_Avoid_: Tenant, Dinas, Organisasi

**Unit Kerja** (`department`):
Bidang, bagian, sekretariat, atau sub-unit organisasi di dalam sebuah OPD.
_Avoid_: Divisi, Seksi, Grup

**Lokasi** (`location`):
Gedung, kantor layanan, atau pintu masuk fisik tempat tamu melapor di sebuah OPD.
_Avoid_: Site, Pos, Ruangan

**Tuan Rumah** (`host`):
Pejabat atau pegawai OPD yang menjadi pihak tujuan dari suatu kunjungan.
_Avoid_: PIC, Pegawai Tujuan, Penerima

**Tamu** (`visitor`):
Individu dari luar atau instansi lain yang datang berkunjung atau mengajukan permohonan kunjungan, termasuk ketua rombongan.
_Avoid_: Pengunjung, Pemohon, Guest

**Kunjungan** (`visit`):
Satu peristiwa atau permohonan kehadiran tamu ke sebuah OPD—baik berjenis Terjadwal maupun Tamu Langsung, untuk individu maupun rombongan.
_Avoid_: Appointment, Booking, Tiket

**Rombongan** (`group_visit`):
Kunjungan yang melibatkan lebih dari satu orang di bawah satu Penanggung Jawab (Ketua Rombongan) dengan satu Tiket Kunjungan bersama.
_Avoid_: Delegasi, Tim

**Tiket Kunjungan** (`visit_pass`):
Bukti digital kunjungan yang telah disetujui berisi Kode Kunjungan dan QR Code untuk proses check-in dan check-out di lobi.
_Avoid_: Voucher, E-Ticket

**Kartu Tamu** (`visitor_badge`):
Kartu tanda pengenal fisik bernomor yang dipinjamkan di meja resepsionis selama tamu berada di area kantor.
_Avoid_: ID Card, Lanyard, Badge

**Ruang Rapat** (`meeting_room`):
Ruangan pertemuan terjadwal milik suatu Lokasi di dalam OPD (termasuk kapasitas, fasilitas, dan opsi khusus Tamu VIP) yang dapat dialokasikan pada suatu Kunjungan.
_Avoid_: Aula Bebas, Room Booking Umum

**Tamu VIP / Protokol VIP** (`vip_visit` / `vip_protocol`):
Status kunjungan prioritas bagi pimpinan daerah, tamu negara/protokol, atau mitra strategis yang memerlukan penugasan Petugas Protokol, pengamanan/parkir khusus, serta notifikasi prioritas ke lobi.
_Avoid_: Tamu Khusus Non-Protokol, Priority Guest
