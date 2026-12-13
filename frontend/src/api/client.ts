import { openUrl, platform, UrlScheme } from "nsh";

import { getConfiguredApiBaseUrl, isNativePlatform } from "../platform/serverConfig";

import type {
  AgencyHostOption,
  AgencyIkmReport,
  AgencyReportSummary,
  AgencyRescheduleResponse,
  AgencySettingsView,
  AgencyUserView,
  AgencyVisitDetailResponse,
  AgencyVisitView,
  AuditLogView,
  AuthUserView,
  DepartmentView,
  HealthResponse,
  KioskScanResponse,
  KioskSessionResponse,
  KioskWalkInResponse,
  LetterheadJson,
  LocationView,
  MeetingRoomView,
  NotificationListResponse,
  NotificationView,
  OperatingHoursJson,
  ParentAgencyDetailResponse,
  ParentAgencyAdminView,
  ParentAgencyView,
  ParentIkmReport,
  ParentReportOverview,
  PublicAgencyDetailResponse,
  PublicAgencySummary,
  PublicVisitCreatedResponse,
  PublicVisitDetailResponse,
  RoomAvailabilityResponse,
  SsoGuestAutofillData,
  SsoProvidersResponse,
  SubmitVisitSurveyInput,
  UnmaskPiiResponse,
  UserRole,
  VipTier,
  VisitKind,
  VisitMemberInput,
  VisitStatus,
} from "./types";

export const DEFAULT_API_BASE_URL = "http://localhost:8000/api/v1";

const NSH_DEV_PORTS = new Set(["8789", "8790", "5173", "4173", "3000"]);

export function resolveApiBaseUrl(): string {
  const configured = getConfiguredApiBaseUrl();
  if (configured) {
    return configured;
  }
  if (isNativePlatform()) {
    return DEFAULT_API_BASE_URL;
  }
  try {
    const raw = UrlScheme.url();
    if (!raw || (!raw.startsWith("http://") && !raw.startsWith("https://"))) {
      return DEFAULT_API_BASE_URL;
    }
    const parsed = new URL(raw);
    if (NSH_DEV_PORTS.has(parsed.port)) {
      return `${parsed.protocol}//${parsed.hostname}:8000/api/v1`;
    }
    return `${parsed.origin}/api/v1`;
  } catch {
    return DEFAULT_API_BASE_URL;
  }
}

export class ApiError extends Error {
  status: number;
  errors: Record<string, string[]>;
  retryAfterSeconds: number | null;

  constructor(
    message: string,
    status: number,
    errors: Record<string, string[]> = {},
    retryAfterSeconds: number | null = null,
  ) {
    super(message);
    this.name = "ApiError";
    this.status = status;
    this.errors = errors;
    this.retryAfterSeconds = retryAfterSeconds;
  }

  fieldError(field: string): string | null {
    const list = this.errors[field];
    return list && list.length > 0 ? list[0] ?? null : null;
  }

  firstError(): string {
    for (const key of Object.keys(this.errors)) {
      const list = this.errors[key];
      if (list && list.length > 0 && list[0]) {
        return list[0];
      }
    }
    return this.message;
  }
}

// Keep an in-flight request and its token scoped to the selected API server.
const csrfByServer = new Map<string, { token?: string; pending?: Promise<string> }>();

export function clearCachedCsrfToken(): void {
  csrfByServer.clear();
}

export async function refreshCsrfToken(
  baseUrl: string = resolveApiBaseUrl(),
): Promise<string> {
  const state = csrfByServer.get(baseUrl) ?? {};
  if (state.pending) return state.pending;
  csrfByServer.set(baseUrl, state);
  state.pending = (async () => {
    const res = await fetch(`${baseUrl}/auth/csrf`, {
      method: "GET",
      credentials: "include",
      headers: {
        Accept: "application/json",
      },
    });
    if (!res.ok) {
      throw new ApiError(
        `Gagal mengambil token CSRF (HTTP ${res.status}).`,
        res.status,
      );
    }
    const data = (await res.json()) as { csrf_token?: string };
    const token = data.csrf_token ?? "";
    state.token = token;
    return token;
  })();
  try {
    return await state.pending;
  } finally {
    delete state.pending;
  }
}

async function ensureCsrfToken(baseUrl: string): Promise<string> {
  const state = csrfByServer.get(baseUrl);
  if (state?.pending) return state.pending;
  if (state?.token) return state.token;
  return refreshCsrfToken(baseUrl);
}

interface RequestOptions {
  method?: "GET" | "POST" | "PUT" | "PATCH" | "DELETE";
  body?: unknown;
  formData?: FormData;
  baseUrl?: string;
}

function buildQuery(
  params: Record<string, string | number | boolean | null | undefined>,
): string {
  const qs = new URLSearchParams();
  for (const [key, val] of Object.entries(params)) {
    if (val === undefined || val === null || val === "") continue;
    qs.set(key, String(val));
  }
  const str = qs.toString();
  return str ? `?${str}` : "";
}

async function parseApiError(response: Response): Promise<ApiError> {
  let message = `Permintaan gagal (HTTP ${response.status}).`;
  let errors: Record<string, string[]> = {};
  const retryAfterHeader = response.headers.get("retry-after");
  const retryAfter = retryAfterHeader ? Number.parseInt(retryAfterHeader, 10) : null;

  try {
    const payload = (await response.json()) as {
      message?: string;
      errors?: Record<string, string[]>;
    };
    if (payload.message && payload.message.trim()) {
      message = payload.message;
    }
    if (payload.errors && typeof payload.errors === "object") {
      errors = payload.errors;
    }
  } catch {
    if (response.status === 401) {
      message = "Sesi berakhir atau tidak terautentikasi. Silakan masuk kembali.";
    } else if (response.status === 403) {
      message = "Anda tidak memiliki izin untuk mengakses tindakan ini.";
    } else if (response.status === 404) {
      message = "Data yang diminta tidak ditemukan.";
    } else if (response.status === 419) {
      message = "Token keamanan (CSRF) kedaluwarsa. Silakan ulangi.";
    } else if (response.status === 429) {
      message = "Terlalu banyak percobaan. Mohon tunggu sebentar lalu coba lagi.";
    }
  }

  return new ApiError(
    message,
    response.status,
    errors,
    Number.isFinite(retryAfter) ? retryAfter : null,
  );
}

async function apiRequest<T>(path: string, opts: RequestOptions = {}): Promise<T> {
  const baseUrl = opts.baseUrl ?? resolveApiBaseUrl();
  const method = opts.method ?? "GET";
  const isMutating = method !== "GET";

  // On Android concurrent first GETs otherwise create distinct cookie sessions.
  if (platform.os === "android" && !isMutating) await ensureCsrfToken(baseUrl);

  const execute = async (): Promise<Response> => {
    const headers: Record<string, string> = {
      Accept: "application/json",
    };
    let fetchBody: BodyInit | undefined;

    if (opts.formData) {
      fetchBody = opts.formData;
    } else if (opts.body !== undefined) {
      headers["Content-Type"] = "application/json";
      fetchBody = JSON.stringify(opts.body);
    }

    if (isMutating) {
      const token = await ensureCsrfToken(baseUrl);
      if (token) {
        headers["X-CSRF-TOKEN"] = token;
      }
    }

    return fetch(`${baseUrl}${path}`, {
      method,
      credentials: "include",
      headers,
      body: fetchBody,
    });
  };

  let res = await execute();
  if (isMutating && (res.status === 419 || res.status === 403)) {
    const error = await parseApiError(res);
    if (res.status === 403 && error.message !== "CSRF token mismatch.") throw error;
    // Replay once only when the CSRF middleware rejected the request.
    csrfByServer.delete(baseUrl);
    await refreshCsrfToken(baseUrl);
    res = await execute();
  }

  if (!res.ok) {
    throw await parseApiError(res);
  }

  return (await res.json()) as T;
}

function buildFormDataPayload(
  fields: Record<string, string | number | boolean | null | undefined>,
  files: Record<string, File | null | undefined>,
): FormData {
  const fd = new FormData();
  for (const [key, val] of Object.entries(fields)) {
    if (val === undefined || val === null || val === "") continue;
    fd.append(key, String(val));
  }
  for (const [key, file] of Object.entries(files)) {
    if (file) {
      fd.append(key, file, file.name);
    }
  }
  return fd;
}

// ---------------------------------------------------------------------------
// Health & Public Asset / Pass URL Helpers
// ---------------------------------------------------------------------------

export async function checkHealth(
  baseUrl: string = resolveApiBaseUrl(),
): Promise<HealthResponse> {
  const response = await fetch(`${baseUrl}/health`, {
    method: "GET",
    headers: {
      Accept: "application/json",
    },
  });

  if (!response.ok) {
    throw new Error(`HTTP ${response.status}`);
  }

  return (await response.json()) as HealthResponse;
}

export function agencyLogoUrl(slug: string): string {
  return `${resolveApiBaseUrl()}/public/agencies/${encodeURIComponent(slug)}/logo`;
}

export function publicQrImageUrl(
  visitCode: string,
  trackingToken: string,
  format: "png" | "svg" = "svg",
): string {
  const qs = buildQuery({ token: trackingToken, format });
  return `${resolveApiBaseUrl()}/public/visits/${encodeURIComponent(visitCode)}/qr${qs}`;
}

export function publicPrintablePassUrl(
  visitCode: string,
  trackingToken: string,
): string {
  const qs = buildQuery({ token: trackingToken });
  return `${resolveApiBaseUrl()}/public/visits/${encodeURIComponent(visitCode)}/pass${qs}`;
}

export async function openVisitBadge(visitId: string | string[]): Promise<boolean> {
  const base = resolveApiBaseUrl();
  const { token } = await apiRequest<{ token: string }>(
    Array.isArray(visitId) ? "/agency/visit-badges" : `/agency/visits/${encodeURIComponent(visitId)}/badge`,
    { method: "POST", body: Array.isArray(visitId) ? { visit_ids: visitId } : {} },
  );
  return openExternalUrl(`${base}/badge-print/${encodeURIComponent(token)}`);
}

export function agencyAttachmentUrl(
  visitId: string,
  kind: "photo" | "letter",
): string {
  return `${resolveApiBaseUrl()}/agency/visits/${encodeURIComponent(visitId)}/attachments/${kind}`;
}

export async function openExternalUrl(url: string): Promise<boolean> {
  const res = await openUrl(url);
  return res.opened;
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

export async function listPublicAgencies(
  q?: string,
): Promise<PublicAgencySummary[]> {
  const res = await apiRequest<{ data: PublicAgencySummary[] }>(
    `/public/agencies${buildQuery({ q })}`,
  );
  return res.data;
}

export async function getPublicAgencyDetail(
  slug: string,
): Promise<PublicAgencyDetailResponse> {
  return apiRequest<PublicAgencyDetailResponse>(
    `/public/agencies/${encodeURIComponent(slug)}`,
  );
}

export interface SubmitPublicVisitPayload {
  department_id: string;
  location_id?: string | null;
  meeting_room_id?: string | null;
  host_user_id?: string | null;
  party_type: "individual" | "group";
  visitor_name: string;
  visitor_origin?: string | null;
  visitor_phone?: string | null;
  visitor_email?: string | null;
  id_doc_type?: string | null;
  id_doc_number?: string | null;
  planned_guest_count?: number | null;
  purpose_category: string;
  purpose_detail?: string | null;
  scheduled_start_at: string;
  scheduled_end_at: string;
  privacy_consent_accepted: boolean;
  members?: VisitMemberInput[];
  letterFile?: File | null;
  photoFile?: File | null;
}

export async function submitPublicVisit(
  slug: string,
  payload: SubmitPublicVisitPayload,
): Promise<PublicVisitCreatedResponse> {
  const hasFiles = Boolean(payload.letterFile || payload.photoFile);
  const path = `/public/agencies/${encodeURIComponent(slug)}/visits`;
  const members = (payload.members ?? []).filter((m) => m.full_name.trim().length > 0);

  if (!hasFiles) {
    return apiRequest<PublicVisitCreatedResponse>(path, {
      method: "POST",
      body: {
        department_id: payload.department_id,
        location_id: payload.location_id || null,
        meeting_room_id: payload.meeting_room_id || null,
        host_user_id: payload.host_user_id || null,
        party_type: payload.party_type,
        visitor_name: payload.visitor_name,
        visitor_origin: payload.visitor_origin || null,
        visitor_phone: payload.visitor_phone || null,
        visitor_email: payload.visitor_email || null,
        id_doc_type: payload.id_doc_type || null,
        id_doc_number: payload.id_doc_number || null,
        planned_guest_count: payload.planned_guest_count ?? null,
        purpose_category: payload.purpose_category,
        purpose_detail: payload.purpose_detail || null,
        scheduled_start_at: payload.scheduled_start_at,
        scheduled_end_at: payload.scheduled_end_at,
        privacy_consent_accepted: payload.privacy_consent_accepted,
        members,
      },
    });
  }

  const formData = buildFormDataPayload(
    {
      department_id: payload.department_id,
      location_id: payload.location_id,
      meeting_room_id: payload.meeting_room_id,
      host_user_id: payload.host_user_id,
      party_type: payload.party_type,
      visitor_name: payload.visitor_name,
      visitor_origin: payload.visitor_origin,
      visitor_phone: payload.visitor_phone,
      visitor_email: payload.visitor_email,
      id_doc_type: payload.id_doc_type,
      id_doc_number: payload.id_doc_number,
      planned_guest_count: payload.planned_guest_count,
      purpose_category: payload.purpose_category,
      purpose_detail: payload.purpose_detail,
      scheduled_start_at: payload.scheduled_start_at,
      scheduled_end_at: payload.scheduled_end_at,
      privacy_consent_accepted: payload.privacy_consent_accepted ? "true" : "false",
      members_json: members.length > 0 ? JSON.stringify(members) : undefined,
    },
    {
      letter: payload.letterFile,
      photo: payload.photoFile,
    },
  );
  return apiRequest<PublicVisitCreatedResponse>(path, {
    method: "POST",
    formData,
  });
}

export async function getPublicVisitDetail(
  code: string,
  token: string,
): Promise<PublicVisitDetailResponse> {
  return apiRequest<PublicVisitDetailResponse>(
    `/public/visits/${encodeURIComponent(code)}${buildQuery({ token })}`,
  );
}

export async function confirmPublicVisitReschedule(
  code: string,
  token: string,
): Promise<PublicVisitDetailResponse> {
  return apiRequest<PublicVisitDetailResponse>(
    `/public/visits/${encodeURIComponent(code)}/confirm-reschedule`,
    {
      method: "POST",
      body: { token },
    },
  );
}

export async function cancelPublicVisit(
  code: string,
  token: string,
  reason?: string | null,
): Promise<PublicVisitDetailResponse> {
  return apiRequest<PublicVisitDetailResponse>(
    `/public/visits/${encodeURIComponent(code)}/cancel`,
    {
      method: "POST",
      body: { token, reason: reason || null },
    },
  );
}

export async function submitPublicVisitSurvey(
  code: string,
  token: string,
  payload: SubmitVisitSurveyInput,
): Promise<PublicVisitDetailResponse> {
  return apiRequest<PublicVisitDetailResponse>(
    `/public/visits/${encodeURIComponent(code)}/survey`,
    {
      method: "POST",
      body: { token, ...payload },
    },
  );
}

// ---------------------------------------------------------------------------
// Kiosk API
// ---------------------------------------------------------------------------

export async function unlockKiosk(
  locationId: string,
  pin: string,
): Promise<KioskSessionResponse> {
  const res = await apiRequest<KioskSessionResponse>("/kiosk/unlock", {
    method: "POST",
    body: { location_id: locationId, pin },
  });
  await refreshCsrfToken();
  return res;
}

export async function getKioskSession(): Promise<KioskSessionResponse> {
  return apiRequest<KioskSessionResponse>("/kiosk/session");
}

export async function lockKiosk(): Promise<void> {
  await apiRequest<{ message: string }>("/kiosk/lock", { method: "POST" });
  await refreshCsrfToken();
}

export interface KioskWalkInPayload {
  department_id: string;
  host_user_id?: string | null;
  party_type: "individual" | "group";
  visitor_name: string;
  visitor_origin?: string | null;
  visitor_phone?: string | null;
  visitor_email?: string | null;
  id_doc_type?: string | null;
  id_doc_number?: string | null;
  planned_guest_count?: number | null;
  purpose_category: string;
  purpose_detail?: string | null;
  privacy_consent_accepted: boolean;
  members?: VisitMemberInput[];
  photoFile?: File | null;
}

export async function submitKioskWalkIn(
  payload: KioskWalkInPayload,
): Promise<KioskWalkInResponse> {
  const members = (payload.members ?? []).filter((m) => m.full_name.trim().length > 0);
  if (!payload.photoFile) {
    return apiRequest<KioskWalkInResponse>("/kiosk/walk-in", {
      method: "POST",
      body: {
        department_id: payload.department_id,
        host_user_id: payload.host_user_id || null,
        party_type: payload.party_type,
        visitor_name: payload.visitor_name,
        visitor_origin: payload.visitor_origin || null,
        visitor_phone: payload.visitor_phone || null,
        visitor_email: payload.visitor_email || null,
        id_doc_type: payload.id_doc_type || null,
        id_doc_number: payload.id_doc_number || null,
        planned_guest_count: payload.planned_guest_count ?? null,
        purpose_category: payload.purpose_category,
        purpose_detail: payload.purpose_detail || null,
        privacy_consent_accepted: payload.privacy_consent_accepted,
        members,
      },
    });
  }
  const formData = buildFormDataPayload(
    {
      department_id: payload.department_id,
      host_user_id: payload.host_user_id,
      party_type: payload.party_type,
      visitor_name: payload.visitor_name,
      visitor_origin: payload.visitor_origin,
      visitor_phone: payload.visitor_phone,
      visitor_email: payload.visitor_email,
      id_doc_type: payload.id_doc_type,
      id_doc_number: payload.id_doc_number,
      planned_guest_count: payload.planned_guest_count,
      purpose_category: payload.purpose_category,
      purpose_detail: payload.purpose_detail,
      privacy_consent_accepted: payload.privacy_consent_accepted ? "true" : "false",
      members_json: members.length > 0 ? JSON.stringify(members) : undefined,
    },
    { photo: payload.photoFile },
  );
  return apiRequest<KioskWalkInResponse>("/kiosk/walk-in", {
    method: "POST",
    formData,
  });
}

export async function scanKioskVisit(payload: {
  code: string;
  actual_guest_count?: number | null;
  action?: "auto" | "check_in" | "check_out";
}): Promise<KioskScanResponse> {
  return apiRequest<KioskScanResponse>("/kiosk/scan", {
    method: "POST",
    body: payload,
  });
}

// ---------------------------------------------------------------------------
// Auth API
// ---------------------------------------------------------------------------

export async function loginStaff(payload: {
  email: string;
  password: string;
  remember?: boolean;
}): Promise<AuthUserView> {
  const res = await apiRequest<{ user: AuthUserView }>("/auth/login", {
    method: "POST",
    body: payload,
  });
  await refreshCsrfToken();
  return res.user;
}

export async function fetchCurrentUser(): Promise<AuthUserView> {
  const res = await apiRequest<{ user: AuthUserView }>("/auth/me");
  return res.user;
}

export async function logoutStaff(): Promise<void> {
  await apiRequest<{ message: string }>("/auth/logout", { method: "POST" });
  await refreshCsrfToken();
}

export async function changeStaffPassword(payload: {
  current_password: string;
  password: string;
  password_confirmation: string;
}): Promise<{ message: string }> {
  return apiRequest<{ message: string }>("/auth/change-password", {
    method: "POST",
    body: payload,
  });
}

export async function getSsoProviders(): Promise<SsoProvidersResponse> {
  return apiRequest<SsoProvidersResponse>("/auth/sso/providers");
}

export function ssoBanjarmasinPintarUrl(
  flow: "staff_login" | "guest_autofill",
  options?: { returnTo?: string; nativeRedirect?: string },
): string {
  const nativeRedirect =
    options?.nativeRedirect ??
    (platform.os !== "web" ? "portaltamu://sso-callback" : undefined);
  const qs = buildQuery({
    flow,
    return_to: options?.returnTo,
    native_redirect: nativeRedirect,
    mode: "redirect",
  });
  return `${resolveApiBaseUrl()}/auth/sso/banjarmasin-pintar/redirect${qs}`;
}

export async function navigateToSsoRedirect(url: string): Promise<boolean> {
  const webLocation = (
    globalThis as { location?: { assign?: (targetUrl: string) => void } }
  ).location;
  if (platform.os === "web" && typeof webLocation?.assign === "function") {
    webLocation.assign(url);
    return true;
  }
  return openExternalUrl(url);
}

export async function consumePublicSsoAutofill(
  ticket: string,
): Promise<SsoGuestAutofillData> {
  const res = await apiRequest<{ data: SsoGuestAutofillData }>(
    "/public/sso/autofill-consume",
    {
      method: "POST",
      body: { ticket },
    },
  );
  return res.data;
}

// ---------------------------------------------------------------------------
// Agency Visits, Notifications & Reports
// ---------------------------------------------------------------------------

export async function listAgencyVisits(filters?: {
  status?: VisitStatus | string | null;
  visit_kind?: VisitKind | string | null;
  department_id?: string | null;
  location_id?: string | null;
  meeting_room_id?: string | null;
  is_vip?: boolean | null;
  date?: string | null;
  search?: string | null;
  limit?: number | null;
}): Promise<AgencyVisitView[]> {
  const res = await apiRequest<{ data: AgencyVisitView[] }>(
    `/agency/visits${buildQuery({
      ...filters,
      is_vip:
        filters?.is_vip === null || filters?.is_vip === undefined
          ? undefined
          : String(filters.is_vip),
    })}`,
  );
  return res.data;
}

export async function getAgencyVisitDetail(
  visitId: string,
): Promise<AgencyVisitDetailResponse> {
  return apiRequest<AgencyVisitDetailResponse>(
    `/agency/visits/${encodeURIComponent(visitId)}`,
  );
}

export interface AgencyWalkInPayload extends KioskWalkInPayload {
  location_id?: string | null;
  actual_guest_count?: number | null;
  visitor_badge_number?: string | null;
}

export async function createAgencyWalkIn(
  payload: AgencyWalkInPayload,
): Promise<AgencyVisitDetailResponse> {
  const members = (payload.members ?? []).filter((m) => m.full_name.trim().length > 0);
  if (!payload.photoFile) {
    return apiRequest<AgencyVisitDetailResponse>("/agency/visits/walk-in", {
      method: "POST",
      body: {
        department_id: payload.department_id,
        location_id: payload.location_id || null,
        host_user_id: payload.host_user_id || null,
        party_type: payload.party_type,
        visitor_name: payload.visitor_name,
        visitor_origin: payload.visitor_origin || null,
        visitor_phone: payload.visitor_phone || null,
        visitor_email: payload.visitor_email || null,
        id_doc_type: payload.id_doc_type || null,
        id_doc_number: payload.id_doc_number || null,
        planned_guest_count: payload.planned_guest_count ?? null,
        actual_guest_count: payload.actual_guest_count ?? null,
        purpose_category: payload.purpose_category,
        purpose_detail: payload.purpose_detail || null,
        visitor_badge_number: payload.visitor_badge_number || null,
        privacy_consent_accepted: payload.privacy_consent_accepted,
        members,
      },
    });
  }
  const formData = buildFormDataPayload(
    {
      department_id: payload.department_id,
      location_id: payload.location_id,
      host_user_id: payload.host_user_id,
      party_type: payload.party_type,
      visitor_name: payload.visitor_name,
      visitor_origin: payload.visitor_origin,
      visitor_phone: payload.visitor_phone,
      visitor_email: payload.visitor_email,
      id_doc_type: payload.id_doc_type,
      id_doc_number: payload.id_doc_number,
      planned_guest_count: payload.planned_guest_count,
      actual_guest_count: payload.actual_guest_count,
      purpose_category: payload.purpose_category,
      purpose_detail: payload.purpose_detail,
      visitor_badge_number: payload.visitor_badge_number,
      privacy_consent_accepted: payload.privacy_consent_accepted ? "true" : "false",
      members_json: members.length > 0 ? JSON.stringify(members) : undefined,
    },
    { photo: payload.photoFile },
  );
  return apiRequest<AgencyVisitDetailResponse>("/agency/visits/walk-in", {
    method: "POST",
    formData,
  });
}

export async function approveAgencyVisit(
  visitId: string,
  payload: {
    location_id?: string | null;
    meeting_room_id?: string | null;
    force_room_conflict?: boolean;
    is_vip?: boolean;
    vip_tier?: VipTier | null;
    protocol_officer_user_id?: string | null;
    protocol_notes?: string | null;
    parking_slot?: string | null;
    note?: string | null;
  },
): Promise<AgencyVisitDetailResponse> {
  return apiRequest<AgencyVisitDetailResponse>(
    `/agency/visits/${encodeURIComponent(visitId)}/approve`,
    { method: "POST", body: payload },
  );
}

export async function updateAgencyVisitProtocol(
  visitId: string,
  payload: {
    is_vip?: boolean;
    vip_tier?: VipTier | null;
    protocol_officer_user_id?: string | null;
    protocol_notes?: string | null;
    parking_slot?: string | null;
    meeting_room_id?: string | null;
    force_room_conflict?: boolean;
    notify_priority?: boolean;
  },
): Promise<AgencyVisitDetailResponse> {
  return apiRequest<AgencyVisitDetailResponse>(
    `/agency/visits/${encodeURIComponent(visitId)}/protocol`,
    { method: "PATCH", body: payload },
  );
}

export async function rejectAgencyVisit(
  visitId: string,
  reason: string,
): Promise<AgencyVisitDetailResponse> {
  return apiRequest<AgencyVisitDetailResponse>(
    `/agency/visits/${encodeURIComponent(visitId)}/reject`,
    { method: "POST", body: { reason } },
  );
}

export async function rescheduleAgencyVisit(
  visitId: string,
  payload: {
    scheduled_start_at: string;
    scheduled_end_at: string;
    meeting_room_id?: string | null;
    force_room_conflict?: boolean;
    reason?: string | null;
  },
): Promise<AgencyRescheduleResponse> {
  return apiRequest<AgencyRescheduleResponse>(
    `/agency/visits/${encodeURIComponent(visitId)}/reschedule`,
    { method: "POST", body: payload },
  );
}

export async function delegateAgencyVisit(
  visitId: string,
  payload: {
    department_id: string;
    host_user_id?: string | null;
    note?: string | null;
  },
): Promise<AgencyVisitDetailResponse> {
  return apiRequest<AgencyVisitDetailResponse>(
    `/agency/visits/${encodeURIComponent(visitId)}/delegate`,
    { method: "POST", body: payload },
  );
}

export async function checkInAgencyVisit(
  visitId: string,
  payload: {
    actual_guest_count?: number | null;
    visitor_badge_number?: string | null;
    location_id?: string | null;
    checked_in_member_ids?: string[];
    note?: string | null;
  },
): Promise<AgencyVisitDetailResponse> {
  return apiRequest<AgencyVisitDetailResponse>(
    `/agency/visits/${encodeURIComponent(visitId)}/check-in`,
    { method: "POST", body: payload },
  );
}

export async function checkOutAgencyVisit(
  visitId: string,
  note?: string | null,
): Promise<AgencyVisitDetailResponse> {
  return apiRequest<AgencyVisitDetailResponse>(
    `/agency/visits/${encodeURIComponent(visitId)}/check-out`,
    { method: "POST", body: { note: note || null } },
  );
}

export async function unmaskVisitPii(
  visitId: string,
  reason: string,
): Promise<UnmaskPiiResponse> {
  return apiRequest<UnmaskPiiResponse>(
    `/agency/visits/${encodeURIComponent(visitId)}/unmask-pii`,
    { method: "POST", body: { reason } },
  );
}

export async function listAgencyHosts(): Promise<AgencyHostOption[]> {
  const res = await apiRequest<{ data: AgencyHostOption[] }>("/agency/hosts");
  return res.data;
}

// Departments CRUD
export async function listAgencyDepartments(
  activeOnly?: boolean,
): Promise<DepartmentView[]> {
  const res = await apiRequest<{ data: DepartmentView[] }>(
    `/agency/departments${buildQuery({ active_only: activeOnly ? "true" : undefined })}`,
  );
  return res.data;
}

export async function createAgencyDepartment(payload: {
  name: string;
  code: string;
  parent_id?: string | null;
  is_active?: boolean;
}): Promise<DepartmentView> {
  const res = await apiRequest<{ data: DepartmentView }>("/agency/departments", {
    method: "POST",
    body: payload,
  });
  return res.data;
}

export async function updateAgencyDepartment(
  deptId: string,
  payload: {
    name?: string;
    code?: string;
    parent_id?: string | null;
    is_active?: boolean;
  },
): Promise<DepartmentView> {
  const res = await apiRequest<{ data: DepartmentView }>(
    `/agency/departments/${encodeURIComponent(deptId)}`,
    { method: "PUT", body: payload },
  );
  return res.data;
}

export async function deleteAgencyDepartment(deptId: string): Promise<void> {
  await apiRequest<{ message: string }>(
    `/agency/departments/${encodeURIComponent(deptId)}`,
    { method: "DELETE" },
  );
}

// Locations CRUD
export async function listAgencyLocations(
  activeOnly?: boolean,
): Promise<LocationView[]> {
  const res = await apiRequest<{ data: LocationView[] }>(
    `/agency/locations${buildQuery({ active_only: activeOnly ? "true" : undefined })}`,
  );
  return res.data;
}

// Meeting Rooms CRUD & Availability
export async function listAgencyMeetingRooms(filters?: {
  location_id?: string | null;
  active_only?: boolean;
}): Promise<MeetingRoomView[]> {
  const res = await apiRequest<{ data: MeetingRoomView[] }>(
    `/agency/meeting-rooms${buildQuery({
      location_id: filters?.location_id,
      active_only: filters?.active_only ? "true" : undefined,
    })}`,
  );
  return res.data;
}

export async function getAgencyRoomAvailability(filters?: {
  date?: string | null;
  location_id?: string | null;
}): Promise<RoomAvailabilityResponse> {
  return apiRequest<RoomAvailabilityResponse>(
    `/agency/meeting-rooms/availability${buildQuery({
      date: filters?.date,
      location_id: filters?.location_id,
    })}`,
  );
}

export async function createAgencyMeetingRoom(payload: {
  location_id: string;
  name: string;
  code: string;
  floor_label?: string | null;
  capacity?: number;
  facilities?: string[];
  is_vip_only?: boolean;
  is_active?: boolean;
}): Promise<MeetingRoomView> {
  const res = await apiRequest<{ data: MeetingRoomView }>("/agency/meeting-rooms", {
    method: "POST",
    body: payload,
  });
  return res.data;
}

export async function updateAgencyMeetingRoom(
  roomId: string,
  payload: {
    location_id?: string;
    name?: string;
    code?: string;
    floor_label?: string | null;
    capacity?: number;
    facilities?: string[];
    is_vip_only?: boolean;
    is_active?: boolean;
  },
): Promise<MeetingRoomView> {
  const res = await apiRequest<{ data: MeetingRoomView }>(
    `/agency/meeting-rooms/${encodeURIComponent(roomId)}`,
    { method: "PUT", body: payload },
  );
  return res.data;
}

export async function deleteAgencyMeetingRoom(roomId: string): Promise<void> {
  await apiRequest<{ message: string }>(
    `/agency/meeting-rooms/${encodeURIComponent(roomId)}`,
    { method: "DELETE" },
  );
}

export async function createAgencyLocation(payload: {
  name: string;
  address?: string | null;
  kiosk_pin?: string | null;
  is_active?: boolean;
}): Promise<LocationView> {
  const res = await apiRequest<{ data: LocationView }>("/agency/locations", {
    method: "POST",
    body: payload,
  });
  return res.data;
}

export async function updateAgencyLocation(
  locationId: string,
  payload: {
    name?: string;
    address?: string | null;
    kiosk_pin?: string | null;
    clear_kiosk_pin?: boolean;
    is_active?: boolean;
  },
): Promise<LocationView> {
  const res = await apiRequest<{ data: LocationView }>(
    `/agency/locations/${encodeURIComponent(locationId)}`,
    { method: "PUT", body: payload },
  );
  return res.data;
}

export async function deleteAgencyLocation(locationId: string): Promise<void> {
  await apiRequest<{ message: string }>(
    `/agency/locations/${encodeURIComponent(locationId)}`,
    { method: "DELETE" },
  );
}

// Agency Users CRUD
export async function listAgencyUsers(): Promise<AgencyUserView[]> {
  const res = await apiRequest<{ data: AgencyUserView[] }>("/agency/users");
  return res.data;
}

export async function createAgencyUser(payload: {
  department_id?: string | null;
  role: UserRole;
  nip?: string | null;
  email: string;
  full_name: string;
  job_title?: string | null;
  password: string;
  is_active?: boolean;
}): Promise<AgencyUserView> {
  const res = await apiRequest<{ data: AgencyUserView }>("/agency/users", {
    method: "POST",
    body: payload,
  });
  return res.data;
}

export async function updateAgencyUser(
  userId: string,
  payload: {
    department_id?: string | null;
    role?: UserRole;
    nip?: string | null;
    email?: string;
    full_name?: string;
    job_title?: string | null;
    password?: string | null;
    is_active?: boolean;
  },
): Promise<AgencyUserView> {
  const res = await apiRequest<{ data: AgencyUserView }>(
    `/agency/users/${encodeURIComponent(userId)}`,
    { method: "PUT", body: payload },
  );
  return res.data;
}

export async function deleteAgencyUser(userId: string): Promise<void> {
  await apiRequest<{ message: string }>(
    `/agency/users/${encodeURIComponent(userId)}`,
    { method: "DELETE" },
  );
}

// Agency Settings
export async function getAgencySettings(): Promise<AgencySettingsView> {
  const res = await apiRequest<{ data: AgencySettingsView }>("/agency/settings");
  return res.data;
}

export async function updateAgencySettings(payload: {
  name?: string;
  short_name?: string;
  letterhead_json?: LetterheadJson;
  operating_hours_json?: OperatingHoursJson;
  require_letter_for_group?: boolean;
  use_visitor_badge?: boolean;
  pii_retention_days?: number;
}): Promise<AgencySettingsView> {
  const res = await apiRequest<{ data: AgencySettingsView }>("/agency/settings", {
    method: "PUT",
    body: payload,
  });
  return res.data;
}

export async function uploadAgencyLogo(
  logoFile: File,
): Promise<AgencySettingsView> {
  const fd = new FormData();
  fd.append("logo", logoFile, logoFile.name);
  const res = await apiRequest<{ data: AgencySettingsView }>(
    "/agency/settings/logo",
    {
      method: "POST",
      formData: fd,
    },
  );
  return res.data;
}

// Reports & Notifications
export interface LogbookEntry {
  date: string;
  arrival: string | null;
  departure: string | null;
  schedule: string;
  visit: Pick<AgencyVisitView,
    "id" | "visit_code" | "visitor_name" | "visitor_origin" | "purpose_category" |
    "purpose_detail" | "checked_in_at" | "checked_out_at" | "status" | "has_photo" |
    "has_letter" | "visitor_badge_number" | "visitor_phone_masked" | "id_doc_number_masked" |
    "planned_guest_count" | "actual_guest_count" | "visit_kind"
  > & { department_name: string; host_name: string | null; location_name: string | null };
}

export interface LogbookPage {
  data: LogbookEntry[];
  page: number;
  size: number;
  has_next: boolean;
  timezone: string;
}

export function getLogbook(filters: AgencyReportFilters, page: number): Promise<LogbookPage> {
  return apiRequest<LogbookPage>(`/agency/reports/logbook${buildQuery({ ...filters, page })}`);
}

export interface AgencyReportFilters {
  search?: string | null;
  from?: string | null;
  to?: string | null;
  department_id?: string | null;
  location_id?: string | null;
  visit_kind?: string | null;
  status?: string | null;
}

export async function getAgencyReportSummary(
  filters?: AgencyReportFilters,
): Promise<AgencyReportSummary> {
  return apiRequest<AgencyReportSummary>(
    `/agency/reports/summary${buildQuery({
      from: filters?.from,
      to: filters?.to,
      department_id: filters?.department_id,
      location_id: filters?.location_id,
      visit_kind: filters?.visit_kind,
      status: filters?.status,
    })}`,
  );
}

export async function getAgencyIkmReport(
  filters?: Pick<AgencyReportFilters, "from" | "to" | "department_id">,
): Promise<AgencyIkmReport> {
  return apiRequest<AgencyIkmReport>(
    `/agency/reports/ikm${buildQuery({
      from: filters?.from,
      to: filters?.to,
      department_id: filters?.department_id,
    })}`,
  );
}

export function agencyReportExportUrl(
  format: "csv" | "xlsx" | "pdf",
  filters?: AgencyReportFilters,
): string {
  return `${resolveApiBaseUrl()}/agency/reports/export${buildQuery({
    format,
    search: filters?.search,
    from: filters?.from,
    to: filters?.to,
    department_id: filters?.department_id,
    location_id: filters?.location_id,
    visit_kind: filters?.visit_kind,
    status: filters?.status,
  })}`;
}

export async function listNotifications(
  unreadOnly = false,
): Promise<NotificationListResponse> {
  return apiRequest<NotificationListResponse>(
    `/notifications${buildQuery({ unread_only: unreadOnly ? "true" : undefined, limit: 30 })}`,
  );
}

export async function markNotificationRead(
  notificationId: string,
): Promise<{ data: NotificationView; unread_count: number }> {
  return apiRequest<{ data: NotificationView; unread_count: number }>(
    `/notifications/${encodeURIComponent(notificationId)}/read`,
    { method: "POST" },
  );
}

// ---------------------------------------------------------------------------
// Parent Portal API
// ---------------------------------------------------------------------------

export async function getParentReportOverview(filters?: {
  from?: string | null;
  to?: string | null;
  agency_id?: string | null;
}): Promise<ParentReportOverview> {
  return apiRequest<ParentReportOverview>(
    `/parent/reports/overview${buildQuery({
      from: filters?.from,
      to: filters?.to,
      agency_id: filters?.agency_id,
    })}`,
  );
}

export async function getParentIkmReport(filters?: {
  from?: string | null;
  to?: string | null;
  agency_id?: string | null;
}): Promise<ParentIkmReport> {
  return apiRequest<ParentIkmReport>(
    `/parent/reports/ikm${buildQuery({
      from: filters?.from,
      to: filters?.to,
      agency_id: filters?.agency_id,
    })}`,
  );
}

export async function listParentAgencies(filters?: {
  q?: string | null;
  is_active?: boolean | null;
}): Promise<ParentAgencyView[]> {
  const res = await apiRequest<{ data: ParentAgencyView[] }>(
    `/parent/agencies${buildQuery({
      q: filters?.q,
      is_active:
        filters?.is_active === null || filters?.is_active === undefined
          ? undefined
          : String(filters.is_active),
    })}`,
  );
  return res.data;
}

export async function getParentAgencyDetail(
  agencyId: string,
): Promise<ParentAgencyDetailResponse> {
  return apiRequest<ParentAgencyDetailResponse>(
    `/parent/agencies/${encodeURIComponent(agencyId)}`,
  );
}

export async function createParentAgency(payload: {
  slug: string;
  name: string;
  short_name: string;
  require_letter_for_group?: boolean;
  use_visitor_badge?: boolean;
  pii_retention_days?: number;
  is_active?: boolean;
}): Promise<ParentAgencyView> {
  const res = await apiRequest<{ data: ParentAgencyView }>("/parent/agencies", {
    method: "POST",
    body: payload,
  });
  return res.data;
}

export async function updateParentAgency(
  agencyId: string,
  payload: {
    slug?: string;
    name?: string;
    short_name?: string;
    require_letter_for_group?: boolean;
    use_visitor_badge?: boolean;
    pii_retention_days?: number;
    is_active?: boolean;
  },
): Promise<ParentAgencyView> {
  const res = await apiRequest<{ data: ParentAgencyView }>(
    `/parent/agencies/${encodeURIComponent(agencyId)}`,
    { method: "PUT", body: payload },
  );
  return res.data;
}

export async function deleteParentAgency(agencyId: string): Promise<void> {
  await apiRequest<{ message: string }>(
    `/parent/agencies/${encodeURIComponent(agencyId)}`,
    { method: "DELETE" },
  );
}

export async function createParentAgencyAdmin(
  agencyId: string,
  payload: {
    full_name: string;
    email: string;
    nip?: string | null;
    job_title?: string | null;
    password: string;
  },
): Promise<ParentAgencyAdminView> {
  const res = await apiRequest<{ data: ParentAgencyAdminView }>(
    `/parent/agencies/${encodeURIComponent(agencyId)}/admin-user`,
    { method: "POST", body: payload },
  );
  return res.data;
}

export async function listParentAuditLogs(filters?: {
  agency_id?: string | null;
  action?: string | null;
  target_type?: string | null;
  search?: string | null;
  limit?: number | null;
}): Promise<AuditLogView[]> {
  const res = await apiRequest<{ data: AuditLogView[] }>(
    `/parent/audit-logs${buildQuery(filters ?? {})}`,
  );
  return res.data;
}
