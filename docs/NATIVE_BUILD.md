# Panduan Build & Rilis Native (Desktop & Android) — Batamu

Aplikasi frontend **Batamu** dibangun di atas **NSH** (`frontend/`), sehingga satu basis kode TypeScript/JSX yang sama dapat dikemas menjadi bundel **Web**, aplikasi **Desktop** (`macos`, `windows`, `linux`), dan aplikasi **Mobile/Tablet** (`android`, `ios`).

Dokumen ini melengkapi [docs/OPERATIONS.md](OPERATIONS.md) untuk kebutuhan distribusi aplikasi Desktop Resepsionis/Admin dan Tablet Kiosk Lobi di instansi Pemerintah Kota Banjarmasin.

---

## 1. Ringkasan Konfigurasi Manifest (`frontend/nsh.json`)

| Properti | Nilai | Keterangan |
| :--- | :--- | :--- |
| `name` | `Batamu` | Nama aplikasi pada OS & installer |
| `id` | `go.id.portaltamudigital` | Bundle ID macOS/iOS & Application ID Android |
| `version` / `build` | `0.2.0` / `2` | Naikkan `build` setiap kali rilis toko/MDM |
| `schemes` | `["portaltamu"]` | Deep-link URI untuk callback SSO Banjarmasin Pintar (`portaltamu://sso-callback`) |

---

## 2. Konfigurasi Runtime Backend Server & Deep-Link SSO

Pada target **Web**, frontend otomatis menyelesaikan URL API melalui origin browser (`https://<domain>/api/v1` atau `:8000/api/v1` saat pengembangan lokal).

Pada target **Desktop & Android**:
1. Saat aplikasi dibuka pertama kali, default backend mengarah ke `http://localhost:8000/api/v1`.
2. Petugas atau Admin TI dapat menekan tombol **Pengaturan Server** di bilah atas aplikasi (atau di layar terkunci **Mode Kiosk**; pada Desktop juga tersedia melalui menu aplikasi **Pengaturan Server API...** / pintasan `Cmd/Ctrl + ,`).
3. Masukkan alamat server produksi Pemda (misalnya `https://batamu.banjarmasinkota.go.id` — akhiran `/api/v1` ditambahkan otomatis), tekan **Uji Koneksi** (memanggil `GET /api/v1/health`), lalu tekan **Simpan**. URL disimpan persisten di `nsh/storage` dengan kunci `portal_tamu.api_base_url`.
4. Untuk **SSO Banjarmasin Pintar** pada aplikasi native:
   - Aplikasi memanggil `/api/v1/auth/sso/banjarmasin-pintar/redirect` dengan `native_redirect=portaltamu://sso-callback`.
   - Setelah autentikasi OIDC selesai pada browser sistem, backend mengarahkan kembali ke `portaltamu://sso-callback?route=...` yang ditangkap `UrlScheme` dan diarahkan ke rute aplikasi terkait.
   - Pastikan URL callback backend (`SSO_BP_REDIRECT_URI`) tetap terdaftar di Identity Provider Banjarmasin Pintar.

---

## 3. Prasyarat Toolchain per Target

| Target | Host OS Build | Prasyarat Toolchain |
| :--- | :--- | :--- |
| `web` | macOS / Linux / Windows | `nsh` CLI |
| `macos` | macOS | Xcode Command Line Tools (`xcode-select --install`), Apple Developer ID certificate untuk `--sign` (opsional saat build lokal) |
| `android` | Linux / macOS / Windows | JDK 17+, Android SDK (platforms, build-tools, platform-tools), keystore untuk rilis |
| `windows` | Windows 10 1809+ | NSH Windows, WebView2 jika menggunakan web view |
| `ubuntu` | Ubuntu 24.04+ | GTK 4.14+, glibc 2.39+, dpkg-dev |

---

## 4. Build lokal dengan NSH

Pasang [NSH CLI](https://nsh.dev/docs/installation/) (diuji dengan 0.9.0) dan Python 3.9+.
Jalankan [skrip build](../scripts/build-native.py) dari akar repositori. Pilih perintah sesuai OS.
Skrip menggunakan `frontend/nsh.json` dan menyimpan paket di `frontend/.nsh/out/<target>/`.

| Platform | Perintah | Paket |
| --- | --- | --- |
| Desktop sesuai OS aktif | `python3 scripts/build-native.py desktop` | Sesuai OS |
| macOS | `python3 scripts/build-native.py macos` | `macos/Batamu.app` |
| Windows (PowerShell) | `py -3 scripts/build-native.py windows` | ZIP berisi EXE dan berkas pendukung |
| Ubuntu | `python3 scripts/build-native.py ubuntu` | DEB dan arsip tar.gz |
| Ubuntu AppImage | `python3 scripts/build-native.py ubuntu --format appimage` | AppImage |
| Android | `python3 scripts/build-native.py android` | `android/Batamu.apk` |
| Android uji lokal | `python3 scripts/build-native.py android --local-http` | `android/local/Batamu.apk` |
| Android Play Store | `python3 scripts/build-native.py android --format aab` | AAB dengan keystore rilis |

Di Windows gunakan `py -3` atau `python` sebagai pengganti `python3`. Ekstrak seluruh ZIP sebelum menjalankan EXE.
Untuk Android, atur `ANDROID_HOME` atau `ANDROID_SDK_ROOT`. Di macOS skrip juga mencari SDK di
`~/Library/Android/sdk`. Build pertama dapat mengunduh runtime NSH.

### Sesi Android dan pengujian emulator

Gunakan skrip di atas untuk semua paket Android. Skrip mengompilasi
`frontend/android/SessionProvider.java` dengan JDK dan mendaftarkannya dalam manifest sementara NSH.
Perintah langsung `nsh package --target android` melewatkan langkah ini.
Cookie disimpan di memori per origin selama proses aplikasi hidup. Setelah proses berhenti,
masuk atau aktifkan kiosk kembali. Perlindungan CSRF tetap aktif.

APK standar dan AAB memerlukan HTTPS. Atur URL HTTPS melalui **Pengaturan Server** sebelum login.
Untuk backend demo di Mac pada port 8000 dan satu emulator aktif, jalankan dari akar proyek:

```bash
python3 scripts/build-native.py android --local-http
adb reverse tcp:8000 tcp:8000
adb install -r frontend/.nsh/out/android/local/Batamu.apk
```

Gunakan `http://localhost:8000/api/v1` pada emulator. ADB hanya meneruskan port TCP ke host.
Opsi ini mengaktifkan HTTP pada manifest APK uji. Pengaturan API Android membatasi
URL HTTP ke loopback. Gunakan data demo dan jangan distribusikan APK lokal.
Skrip menolak opsi ini untuk AAB atau build dengan keystore rilis.
Setelah pengujian, jalankan `adb reverse --remove tcp:8000`.

### Penandatanganan

- macOS memakai tanda tangan ad hoc secara default. Untuk Developer ID, atur `MACOS_SIGNING_IDENTITY` sesuai sertifikat dan kunci privat yang sudah tersedia di Keychain. Skrip tidak melakukan notarisasi.
- Android memakai debug key untuk APK uji. Untuk APK rilis atau AAB, atur `ANDROID_KEYSTORE` ke lokasi file keystore, `ANDROID_KEY_ALIAS` ke alias kunci, dan `NSH_KEYSTORE_PASSWORD` melalui pengelola rahasia. Simpan keystore di luar repositori.

### Tes frontend dan build web

```bash
cd frontend
nsh check
nsh test
nsh package --target web
```

---

## 5. Panduan Khusus Tablet Kiosk Lobi Android (Lock Task Mode / Screen Pinning)

Untuk perangkat tablet lobi yang difungsikan khusus sebagai **Kiosk Mandiri OPD**:

1. **Instalasi & Pengaturan Server**:
   - Pasang APK `Batamu` (`go.id.portaltamudigital`) di tablet Android.
   - Buka **Mode Kiosk** -> tekan **Pengaturan Server** -> masukkan URL HTTPS instansi -> uji koneksi & simpan.
   - Buka kunci lokasi dengan **PIN Lokasi Kiosk** dari Admin OPD (hanya perlu sekali selama sesi tablet aktif atau hingga tablet dikunci ulang).
2. **Aktifkan Screen Pinning / Lock Task Mode**:
   - **Tanpa MDM (Screen Pinning standar Android)**: aktifkan *App Pinning* pada **Setelan > Keamanan > Sematkan aplikasi**, buka aplikasi pada menu **Mode Kiosk**, lalu sematkan layar sehingga tamu tidak dapat berpindah aplikasi tanpa PIN perangkat.
   - **Dengan MDM / ADB Device Owner (Direkomendasikan untuk lobi permanen)**:
     ```bash
     # Jadikan Batamu sebagai device-owner / izinkan lock task via MDM atau ADB (perangkat baru sebelum tambah akun Google):
     adb shell dpm set-device-owner go.id.portaltamudigital/.DeviceAdminReceiver
     ```
     Atau konfigurasi daftar allow-list Lock Task Mode melalui konsol MDM Android Enterprise instansi.
3. **Navigasi Tombol Kembali Android**:
   - `frontend/src/platform/nativeBridge.ts` mendaftarkan `BackHandler` agar tombol kembali fisik/gestur pada rute selain beranda kembali ke layar utama alih-alih langsung keluar dari aplikasi.

---

## 6. Otomatisasi Rilis via GitHub Actions

Workflow CI [`.github/workflows/native-release.yml`](../.github/workflows/native-release.yml) mendukung pemicu manual (`workflow_dispatch`) maupun tag versi (`v*`) untuk membangun artefak **Web**, **macOS**, **Android**, **Windows**, dan **Linux** secara terpisah dan mengunggahnya sebagai workflow artifacts.

Pilih **Actions → Native & Web Release Build → Run workflow** untuk menjalankan semua target.
CI memakai NSH v0.9.0. Untuk menandatangani APK rilis, isi GitHub Actions secrets
`ANDROID_KEYSTORE_BASE64` (isi keystore dalam Base64), `ANDROID_KEY_ALIAS` dan `NSH_KEYSTORE_PASSWORD`.
Tanpa ketiganya CI menghasilkan APK uji. Untuk macOS, isi `MACOS_SIGNING_IDENTITY` hanya jika identitas tersedia di Keychain runner.
