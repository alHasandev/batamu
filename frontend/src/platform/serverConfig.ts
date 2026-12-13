import { platform, signal, Storage } from "nsh";

export const SERVER_URL_STORAGE_KEY = "portal_tamu.api_base_url";

export const configuredApiBaseUrl = signal<string | null>(null);
export const serverConfigLoaded = signal(false);
export const serverSettingsModalOpen = signal(false);

export function isNativePlatform(): boolean {
  return platform.os !== "web";
}

export function normalizeApiBaseUrl(raw: string): string {
  const trimmed = raw.trim();
  if (!trimmed) {
    throw new Error("URL server backend tidak boleh kosong.");
  }

  let parsed: URL;
  try {
    parsed = new URL(trimmed);
  } catch {
    throw new Error("Format URL tidak valid. Contoh: https://batamu.banjarmasinkota.go.id");
  }

  if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
    throw new Error("URL server harus menggunakan skema http:// atau https://.");
  }

  if (platform.os === "android" && parsed.protocol === "http:" &&
      !["localhost", "127.0.0.1", "[::1]"].includes(parsed.hostname)) {
    throw new Error("Gunakan HTTPS untuk server Android. HTTP hanya untuk pengujian lokal.");
  }

  const cleanPath = parsed.pathname.replace(/\/+$/, "");
  const finalPath = cleanPath.endsWith("/api/v1")
    ? cleanPath
    : cleanPath === "" || cleanPath === "/"
      ? "/api/v1"
      : `${cleanPath}/api/v1`;

  return `${parsed.origin}${finalPath}`;
}

export function getConfiguredApiBaseUrl(): string | null {
  return configuredApiBaseUrl();
}

export async function initServerConfig(): Promise<void> {
  try {
    if (!isNativePlatform()) {
      configuredApiBaseUrl.set(null);
      return;
    }
    const saved = await Storage.getItem(SERVER_URL_STORAGE_KEY);
    if (saved && saved.trim()) {
      try {
        configuredApiBaseUrl.set(normalizeApiBaseUrl(saved));
      } catch {
        configuredApiBaseUrl.set(null);
      }
    } else {
      configuredApiBaseUrl.set(null);
    }
  } catch {
    configuredApiBaseUrl.set(null);
  } finally {
    serverConfigLoaded.set(true);
  }
}

export async function saveServerBaseUrl(raw: string): Promise<string> {
  const normalized = normalizeApiBaseUrl(raw);
  await Storage.setItem(SERVER_URL_STORAGE_KEY, normalized);
  configuredApiBaseUrl.set(normalized);
  return normalized;
}

export async function resetServerBaseUrl(): Promise<void> {
  try {
    await Storage.removeItem(SERVER_URL_STORAGE_KEY);
  } finally {
    configuredApiBaseUrl.set(null);
  }
}
