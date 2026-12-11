# Panduan Build & Rilis Native (Desktop & Android) — Portal Tamu Digital

Aplikasi frontend **Portal Tamu Digital Multi-OPD** dibangun di atas **NSH** (`frontend/`), sehingga satu basis kode TypeScript/JSX yang sama dapat dikemas menjadi bundel **Web**, aplikasi **Desktop** (`macos`, `windows`, `linux`), dan aplikasi **Mobile/Tablet** (`android`, `ios`).

Dokumen ini melengkapi [docs/OPERATIONS.md](OPERATIONS.md) untuk kebutuhan distribusi aplikasi Desktop Resepsionis/Admin dan Tablet Kiosk Lobi di instansi Pemerintah Kota Banjarmasin.

---

## 1. Ringkasan Konfigurasi Manifest (`frontend/nsh.json`)

| Properti | Nilai | Keterangan |
| :--- | :--- | :--- |
| `name` | `Portal Tamu Digital` | Nama aplikasi pada OS & installer |
| `id` | `go.id.portaltamudigital` | Bundle ID macOS/iOS & Application ID Android |
| `version` / `build` | `0.2.0` / `2` | Naikkan `build` setiap kali rilis toko/MDM |
| `schemes` | `["portaltamu"]` | Deep-link URI untuk callback SSO Banjarmasin Pintar (`portaltamu://sso-callback`) |

---

## 2. Konfigurasi Runtime Backend Server & Deep-Link SSO

Pada target **Web**, frontend otomatis menyelesaikan URL API melalui origin browser (`https://<domain>/api/v1` atau `:8000/api/v1` saat pengembangan lokal).

Pada target **Desktop & Android**:
1. Saat aplikasi dibuka pertama kali, default backend mengarah ke `http://localhost:8000/api/v1`.
2. Petugas atau Admin TI dapat menekan tombol **Pengaturan Server** di bilah atas aplikasi (atau di layar terkunci **Mode Kiosk**; pada Desktop juga tersedia melalui menu aplikasi **Pengaturan Server API...** / pintasan `Cmd/Ctrl + ,`).
3. Masukkan alamat server produksi Pemda (misalnya `https://tamu.banjarmasinkota.go.id` — akhiran `/api/v1` ditambahkan otomatis), tekan **Uji Koneksi** (memanggil `GET /api/v1/health`), lalu tekan **Simpan**. URL disimpan persisten di `nsh/storage` dengan kunci `portal_tamu.api_base_url`.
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
| `android` | Linux / macOS | JDK 17+, Android SDK (`ANDROID_HOME`, `platform-tools`, `build-tools`, Android NDK bila diminta runtime NSH), serta keystore rilis (`.jks` / `.keystore`) |
| `windows` | Windows | Visual Studio Build Tools (MSVC C++ + Windows SDK) |
| `linux` | Linux (Ubuntu/Debian) | `clang`, `lld`, `pkg-config`, paket pengembangan GTK/X11/Wayland/Fontconfig sesuai runtime NSH (`libx11-dev`, `libxkbcommon-dev`, `libfontconfig1-dev`, `libgtk-3-dev`) |

---

## 4. Perintah Build Lokal & Distribusi

Seluruh perintah dijalankan dari direktori `frontend/`:

### Web (Produksi Caddy/Nginx)
```bash
cd frontend
nsh check
nsh test
nsh package --target web
# Keluaran: frontend/.nsh/out/Portal Tamu Digital/
```

### Desktop macOS (`.app` / `.dmg`)
```bash
cd frontend
nsh package --target macos
# Opsional: signing dengan Apple Developer ID
# nsh package --target macos --sign "Developer ID Application: Pemkot Banjarmasin (TEAMID)"
# Keluaran: frontend/.nsh/out/
```

### Desktop Windows (`.exe` / `.msi`) & Linux (`.AppImage` / `.deb`)
```bash
cd frontend
nsh package --target windows
# atau
nsh package --target linux --format appimage
```

### Android Tablet Kiosk / Mobile (`.apk` / `.aab`)
```bash
cd frontend
# Pastikan ANDROID_HOME sudah menunjuk ke direktori Android SDK
nsh package --target android --format apk
# Untuk Play Store / distribusi bertanda tangan:
# nsh package --target android --format aab --keystore /path/ke/release.keystore
```

---

## 5. Panduan Khusus Tablet Kiosk Lobi Android (Lock Task Mode / Screen Pinning)

Untuk perangkat tablet lobi yang difungsikan khusus sebagai **Kiosk Mandiri OPD**:

1. **Instalasi & Pengaturan Server**:
   - Pasang APK `Portal Tamu Digital` (`go.id.portaltamudigital`) di tablet Android.
   - Buka **Mode Kiosk** -> tekan **Pengaturan Server** -> masukkan URL HTTPS instansi -> uji koneksi & simpan.
   - Buka kunci lokasi dengan **PIN Lokasi Kiosk** dari Admin OPD (hanya perlu sekali selama sesi tablet aktif atau hingga tablet dikunci ulang).
2. **Aktifkan Screen Pinning / Lock Task Mode**:
   - **Tanpa MDM (Screen Pinning standar Android)**: aktifkan *App Pinning* pada **Setelan > Keamanan > Sematkan aplikasi**, buka aplikasi pada menu **Mode Kiosk**, lalu sematkan layar sehingga tamu tidak dapat berpindah aplikasi tanpa PIN perangkat.
   - **Dengan MDM / ADB Device Owner (Direkomendasikan untuk lobi permanen)**:
     ```bash
     # Jadikan Portal Tamu Digital sebagai device-owner / izinkan lock task via MDM atau ADB (perangkat baru sebelum tambah akun Google):
     adb shell dpm set-device-owner go.id.portaltamudigital/.DeviceAdminReceiver
     ```
     Atau konfigurasi daftar allow-list Lock Task Mode melalui konsol MDM Android Enterprise instansi.
3. **Navigasi Tombol Kembali Android**:
   - `frontend/src/platform/nativeBridge.ts` mendaftarkan `BackHandler` agar tombol kembali fisik/gestur pada rute selain beranda kembali ke layar utama alih-alih langsung keluar dari aplikasi.

---

## 6. Otomatisasi Rilis via GitHub Actions

Workflow CI [`.github/workflows/native-release.yml`](../.github/workflows/native-release.yml) mendukung pemicu manual (`workflow_dispatch`) maupun tag versi (`v*`) untuk membangun artefak **Web**, **macOS**, **Android**, **Windows**, dan **Linux** secara terpisah dan mengunggahnya sebagai workflow artifacts.
