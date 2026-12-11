import { effect, signal, Text, untracked, type JSX } from "nsh";

import {
  checkHealth,
  DEFAULT_API_BASE_URL,
  resolveApiBaseUrl,
} from "../api/client";
import {
  normalizeApiBaseUrl,
  resetServerBaseUrl,
  saveServerBaseUrl,
  serverSettingsModalOpen,
} from "../platform/serverConfig";
import { bootstrapSession } from "../state/session";
import { AlertBanner, AppButton, AppInput, ModalDialog } from "./ui";

export function openServerSettingsModal(): void {
  serverSettingsModalOpen.set(true);
}

export function ServerSettingsModal(): JSX.Element {
  const urlInput = signal(resolveApiBaseUrl());
  const busy = signal(false);
  const statusError = signal<string | null>(null);
  const statusSuccess = signal<string | null>(null);

  effect(() => {
    if (serverSettingsModalOpen()) {
      untracked(() => {
        urlInput.set(resolveApiBaseUrl());
        statusError.set(null);
        statusSuccess.set(null);
      });
    }
  });

  function closeModal(): void {
    statusError.set(null);
    statusSuccess.set(null);
    serverSettingsModalOpen.set(false);
  }

  async function handleTestConnection(): Promise<void> {
    statusError.set(null);
    statusSuccess.set(null);
    busy.set(true);
    try {
      const normalized = normalizeApiBaseUrl(urlInput());
      urlInput.set(normalized);
      const health = await checkHealth(normalized);
      statusSuccess.set(
        `Terhubung ke ${health.service || "Portal Tamu Digital API"} (status: ${health.status}, versi: ${health.version}).`,
      );
    } catch (err) {
      statusError.set(
        err instanceof Error
          ? `Gagal terhubung ke server: ${err.message}`
          : "Gagal memeriksa kesehatan server backend.",
      );
    } finally {
      busy.set(false);
    }
  }

  async function handleSave(): Promise<void> {
    statusError.set(null);
    statusSuccess.set(null);
    busy.set(true);
    try {
      const saved = await saveServerBaseUrl(urlInput());
      urlInput.set(saved);
      await bootstrapSession();
      statusSuccess.set(`URL server disimpan: ${saved}`);
      serverSettingsModalOpen.set(false);
    } catch (err) {
      statusError.set(
        err instanceof Error ? err.message : "Gagal menyimpan URL server.",
      );
    } finally {
      busy.set(false);
    }
  }

  async function handleReset(): Promise<void> {
    statusError.set(null);
    statusSuccess.set(null);
    busy.set(true);
    try {
      await resetServerBaseUrl();
      urlInput.set(DEFAULT_API_BASE_URL);
      await bootstrapSession();
      statusSuccess.set(
        `URL server dikembalikan ke bawaan (${DEFAULT_API_BASE_URL}).`,
      );
    } finally {
      busy.set(false);
    }
  }

  return (
    <ModalDialog
      open={serverSettingsModalOpen()}
      title="Pengaturan Server Backend API"
      onClose={closeModal}
      footer={
        <>
          <AppButton
            testID="server-settings-reset-btn"
            label="Reset Default"
            variant="ghost"
            disabled={busy()}
            onPress={() => void handleReset()}
          />
          <AppButton
            testID="server-settings-test-btn"
            label="Uji Koneksi"
            variant="secondary"
            busy={busy()}
            onPress={() => void handleTestConnection()}
          />
          <AppButton
            testID="server-settings-save-btn"
            label="Simpan"
            busy={busy()}
            onPress={() => void handleSave()}
          />
        </>
      }
    >
      <Text class="text-xs text-slate-600 leading-5">
        Atur alamat server Laravel Rust Portal Tamu Digital untuk aplikasi Desktop/Android. Endpoint `/api/v1` akan ditambahkan otomatis jika belum dicantumkan.
      </Text>
      <If when={Boolean(statusError())}>
        <AlertBanner tone="danger" message={statusError() ?? ""} />
      </If>
      <If when={Boolean(statusSuccess())}>
        <AlertBanner tone="success" message={statusSuccess() ?? ""} />
      </If>
      <AppInput
        testID="server-settings-url-input"
        label="Alamat Server Backend (HTTP / HTTPS)"
        required
        value={urlInput()}
        placeholder="https://tamu.banjarmasinkota.go.id/api/v1"
        hint={`Aktif saat ini: ${resolveApiBaseUrl()}`}
        onChange={(v) => urlInput.set(v)}
      />
    </ModalDialog>
  );
}
