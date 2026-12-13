#!/usr/bin/env python3
"""Package the Batamu NSH frontend from any working directory."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

FRONTEND = Path(__file__).resolve().parents[1] / "frontend"
HOSTS = {"darwin": "macos", "win32": "windows", "linux": "ubuntu"}


def package_android(cmd, sdk, local_http):
    # Stage the manifest so parallel builds and release settings remain independent.
    with tempfile.TemporaryDirectory(prefix="batamu-") as tmp:
        project = Path(tmp)
        shutil.copytree(FRONTEND / "src", project / "src")
        for name in ("App.tsx", "tsconfig.json"):
            shutil.copy2(FRONTEND / name, project)
        config = json.loads((FRONTEND / "nsh.json").read_text(encoding="utf-8"))
        android = config.setdefault("android", {})
        android["usesCleartextTraffic"] = local_http
        classes = project / "classes"
        classes.mkdir()
        platforms = [p for p in (sdk / "platforms").glob("android-*/android.jar")
                     if p.parent.name[8:].isdigit()]
        if not platforms:
            sys.exit("Pasang Android SDK Platform terlebih dahulu.")
        platform = max(platforms, key=lambda p: int(p.parent.name[8:]))
        subprocess.run(["javac", "--release", "11", "-cp", platform, "-d", classes,
                        FRONTEND / "android/SessionProvider.java"], check=True)
        subprocess.run(["jar", "cf", project / "session.jar", "-C", classes, "."], check=True)
        android.setdefault("libraries", []).append("session.jar")
        android.setdefault("application", []).append(
            '<provider android:name="go.id.portaltamudigital.SessionProvider" '
            'android:authorities="${applicationId}.sessions" android:exported="false"/>')
        (project / "nsh.json").write_text(json.dumps(config), encoding="utf-8")
        return subprocess.run(cmd + [str(project)], cwd=FRONTEND)


def main():
    parser = argparse.ArgumentParser(description="Build aplikasi Batamu dengan NSH")
    parser.add_argument("target", choices=["desktop", "macos", "windows", "ubuntu", "android"],
                        help="desktop memilih platform komputer ini")
    parser.add_argument("--format", choices=["deb", "appimage", "apk", "aab"])
    parser.add_argument("--local-http", action="store_true", help="Izinkan HTTP pada APK uji lokal")
    args = parser.parse_args()
    if args.local_http and (args.target != "android" or args.format == "aab"):
        parser.error("--local-http hanya untuk APK uji Android.")
    host = HOSTS.get(sys.platform)
    target = host if args.target == "desktop" else args.target
    if not host or target not in (host, "android"):
        parser.error(f"Jalankan build {args.target} pada OS tujuan atau gunakan GitHub Actions.")
    formats = {"ubuntu": ("deb", "appimage"), "android": ("apk", "aab")}
    allowed = formats.get(target, ())
    if args.format and args.format not in allowed:
        parser.error(f"Format {args.format} tidak tersedia untuk {target}.")
    nsh = shutil.which("nsh")
    if not nsh:
        parser.error("NSH CLI tidak ditemukan di PATH. Lihat docs/NATIVE_BUILD.md.")
    out = Path(".nsh/out") / target
    if args.local_http:
        out = out / "local"
    cmd = [nsh, "package", "--target", "linux" if target == "ubuntu" else target,
           "--out", str(out)]
    if allowed:
        cmd.extend(["--format", args.format or allowed[0]])
    if target == "macos" and os.getenv("MACOS_SIGNING_IDENTITY"):
        cmd.extend(["--sign", os.environ["MACOS_SIGNING_IDENTITY"]])
    if target == "android":
        sdk = os.getenv("ANDROID_HOME") or os.getenv("ANDROID_SDK_ROOT")
        if not sdk and host == "macos":
            sdk = str(Path.home() / "Library/Android/sdk")
        if not sdk or not Path(sdk).is_dir() or not all(shutil.which(tool) for tool in ("java", "javac", "jar")):
            parser.error("Pasang JDK dan atur ANDROID_HOME ke direktori Android SDK.")
        os.environ["ANDROID_HOME"] = str(Path(sdk).resolve())
        key = os.getenv("ANDROID_KEYSTORE")
        alias = os.getenv("ANDROID_KEY_ALIAS")
        password = os.getenv("NSH_KEYSTORE_PASSWORD")
        if args.local_http and (key or alias or password):
            parser.error("APK dengan keystore rilis wajib menggunakan HTTPS.")
        if key or alias or password or args.format == "aab":
            if not (key and alias and password and Path(key).is_file()):
                parser.error("Signing memerlukan ANDROID_KEYSTORE (file), ANDROID_KEY_ALIAS dan NSH_KEYSTORE_PASSWORD.")
            cmd.extend(["--keystore", str(Path(key).resolve()), "--key-alias", alias])
        else:
            print("APK uji menggunakan debug key.", flush=True)
        result = package_android(cmd, Path(sdk).resolve(), args.local_http)
    else:
        result = subprocess.run(cmd, cwd=FRONTEND)
    if result.returncode == 0:
        print(f"Hasil build: {FRONTEND / out}")
    return result.returncode


if __name__ == "__main__":
    sys.exit(main())
