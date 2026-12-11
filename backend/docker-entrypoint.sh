#!/bin/sh
set -eu

cmd="${1:-serve}"

case "$cmd" in
  serve)
    echo "[portal-tamu-backend] Menjalankan migrasi database..."
    attempt=1
    until ./backend migrate --force; do
      if [ "$attempt" -ge 15 ]; then
        echo "[portal-tamu-backend] Migrasi database gagal setelah $attempt percobaan." >&2
        exit 1
      fi
      attempt=$((attempt + 1))
      sleep 2
    done

    if [ -n "${AWS_BUCKET:-}" ] && [ -n "${AWS_ACCESS_KEY_ID:-}" ] && [ -n "${AWS_SECRET_ACCESS_KEY:-}" ]; then
      echo "[portal-tamu-backend] Memverifikasi koneksi layanan S3 eksternal (bucket: ${AWS_BUCKET})..."
      if ! ./backend storage:init; then
        if [ "${STORAGE_INIT_STRICT:-false}" = "true" ]; then
          echo "[portal-tamu-backend] Verifikasi layanan S3 eksternal gagal (STORAGE_INIT_STRICT=true)." >&2
          exit 1
        fi
        echo "[portal-tamu-backend] Peringatan: storage:init gagal atau bucket S3 eksternal belum dapat dijangkau; server tetap dijalankan." >&2
      fi
    else
      echo "[portal-tamu-backend] Env secret S3 eksternal belum diisi; melewati storage:init saat startup."
    fi

    if [ "${SEED_DEMO:-false}" = "true" ]; then
      echo "[portal-tamu-backend] Menjalankan seeder data demo (idempoten)..."
      ./backend db:seed --force
    fi

    exec ./backend serve
    ;;
  queue:work|schedule:work)
    exec ./backend "$@"
    ;;
  *)
    exec ./backend "$@"
    ;;
esac
