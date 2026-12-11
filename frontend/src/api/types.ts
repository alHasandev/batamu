export type UserRole =
  | "super_admin"
  | "agency_admin"
  | "approver_host"
  | "receptionist"
  | "executive";

export type VisitKind = "scheduled" | "walk_in";
export type PartyType = "individual" | "group";
export type VisitStatus =
  | "submitted"
  | "approved"
  | "rejected"
  | "rescheduled"
  | "checked_in"
  | "checked_out"
  | "auto_closed_unreported"
  | "cancelled"
  | "expired";

export type IdDocType = "ktp" | "sim" | "paspor" | "kartu_pegawai" | "lainnya";
export type VipTier = "vvip" | "vip_pimpinan" | "vip_tamu_negara" | "vip_mitra";

export interface HealthResponse {
  status: string;
  service: string;
  version: string;
}

export interface SsoProviderStatus {
  enabled: boolean;
  provider_name: string;
  guest_autofill_enabled: boolean;
  staff_redirect_url: string;
  guest_autofill_redirect_url: string;
}

export interface SsoProvidersResponse {
  banjarmasin_pintar: SsoProviderStatus;
}

export interface SsoGuestAutofillData {
  visitor_name: string | null;
  visitor_email: string | null;
  visitor_phone: string | null;
  visitor_origin: string | null;
  id_doc_type: IdDocType | null;
  id_doc_number: string | null;
}

export interface AuthAgencyInfo {
  id: string;
  slug: string;
  name: string;
  short_name: string;
}

export interface AuthUserView {
  id: string;
  agency_id: string | null;
  department_id: string | null;
  role: UserRole;
  nip: string | null;
  email: string;
  full_name: string;
  job_title: string | null;
  sso_provider?: string | null;
  is_active: boolean;
  agency: AuthAgencyInfo | null;
}

export interface OperatingDayHours {
  open: string;
  close: string;
}

export interface OperatingHoursJson {
  timezone?: string;
  days?: Record<string, OperatingDayHours>;
}

export interface LetterheadJson {
  header_line_1?: string;
  header_line_2?: string;
  address?: string;
}

export interface PublicAgencySummary {
  id: string;
  slug: string;
  name: string;
  short_name: string;
  logo_object_key: string | null;
  operating_hours_json: OperatingHoursJson;
  require_letter_for_group: boolean;
  use_visitor_badge: boolean;
}

export interface PublicDepartmentItem {
  id: string;
  parent_id: string | null;
  name: string;
  code: string;
}

export interface PublicLocationItem {
  id: string;
  name: string;
  address: string | null;
}

export interface PublicMeetingRoomItem {
  id: string;
  location_id: string;
  name: string;
  code: string;
  floor_label: string | null;
  capacity: number;
  facilities_json: string[];
}

export interface PublicHostItem {
  id: string;
  department_id: string | null;
  full_name: string;
  job_title: string | null;
}

export interface PublicAgencyDetailResponse {
  agency: PublicAgencySummary;
  departments: PublicDepartmentItem[];
  locations: PublicLocationItem[];
  meeting_rooms: PublicMeetingRoomItem[];
  hosts: PublicHostItem[];
}

export interface VisitMemberInput {
  full_name: string;
  title_or_role?: string;
}

export interface ScheduleWarning {
  code: string;
  message: string;
  metadata?: unknown;
}

export interface PublicVisitMemberView {
  id: string;
  full_name: string;
  title_or_role: string | null;
  checked_in: boolean;
}

export interface PublicVisitEventView {
  id: string;
  event_type: string;
  note: string | null;
  metadata_json: Record<string, unknown>;
  created_at: string;
}

export interface PublicVisitView {
  id: string;
  agency_id: string;
  department_id: string;
  location_id: string | null;
  meeting_room_id: string | null;
  host_user_id: string | null;
  visit_code: string;
  visit_kind: VisitKind;
  party_type: PartyType;
  status: VisitStatus;
  visitor_name: string;
  visitor_origin: string | null;
  visitor_phone_masked: string | null;
  visitor_email: string | null;
  id_doc_type: IdDocType | null;
  id_doc_number_masked: string | null;
  has_photo: boolean;
  has_letter: boolean;
  planned_guest_count: number;
  actual_guest_count: number | null;
  purpose_category: string;
  purpose_detail: string | null;
  scheduled_start_at: string | null;
  scheduled_end_at: string | null;
  visitor_badge_number: string | null;
  checked_in_at: string | null;
  checked_out_at: string | null;
  created_at: string;
}

export interface PublicVisitCreatedResponse {
  visit: PublicVisitView;
  visit_code: string;
  tracking_token: string;
  tracking_url: string;
  members: PublicVisitMemberView[];
  warnings: ScheduleWarning[];
}

export type SurveyChannel = "web_tracking" | "kiosk";

export interface PublicVisitSurveyView {
  id: string;
  u1_persyaratan: number;
  u2_prosedur: number;
  u3_waktu: number;
  u4_biaya: number;
  u5_produk: number;
  u6_kompetensi: number;
  u7_perilaku: number;
  u8_pengaduan: number;
  u9_sarana: number;
  nrr_score: number;
  ikm_value: number;
  service_grade: string;
  service_label: string;
  feedback_comment: string | null;
  submitted_channel: SurveyChannel;
  submitted_at: string;
}

export interface SubmitVisitSurveyInput {
  u1_persyaratan: number;
  u2_prosedur: number;
  u3_waktu: number;
  u4_biaya: number;
  u5_produk: number;
  u6_kompetensi: number;
  u7_perilaku: number;
  u8_pengaduan: number;
  u9_sarana: number;
  feedback_comment?: string | null;
  submitted_channel?: SurveyChannel;
}

export interface PublicVisitDetailResponse {
  data: PublicVisitView;
  agency: PublicAgencySummary;
  department: PublicDepartmentItem | null;
  location: PublicLocationItem | null;
  meeting_room: PublicMeetingRoomItem | null;
  host: PublicHostItem | null;
  members: PublicVisitMemberView[];
  events: PublicVisitEventView[];
  can_confirm_reschedule: boolean;
  can_cancel: boolean;
  has_qr_pass: boolean;
  survey_eligible: boolean;
  survey: PublicVisitSurveyView | null;
}

export interface KioskSessionResponse {
  agency: PublicAgencySummary;
  location: PublicLocationItem;
  departments: PublicDepartmentItem[];
  hosts: PublicHostItem[];
}

export interface KioskWalkInResponse {
  visit: PublicVisitView;
  visit_code: string;
  members: PublicVisitMemberView[];
}

export interface KioskScanResponse {
  action: "checked_in" | "checked_out";
  visit: PublicVisitView;
  members: PublicVisitMemberView[];
}

export interface AgencyVisitView extends PublicVisitView {
  is_vip: boolean;
  vip_tier: VipTier | null;
  protocol_officer_user_id: string | null;
  protocol_notes: string | null;
  parking_slot: string | null;
  vip_priority_notified_at: string | null;
  anonymized_at: string | null;
}

export interface MeetingRoomView {
  id: string;
  agency_id: string;
  location_id: string;
  location_name: string | null;
  name: string;
  code: string;
  floor_label: string | null;
  capacity: number;
  facilities: string[];
  is_vip_only: boolean;
  is_active: boolean;
  created_at: string;
  updated_at: string;
}

export interface RoomBookedSlotView {
  visit_id: string;
  visit_code: string;
  status: VisitStatus;
  is_vip: boolean;
  purpose_category: string;
  scheduled_start_at: string | null;
  scheduled_end_at: string | null;
}

export interface RoomAvailabilityItem {
  room: MeetingRoomView;
  booked_slots: RoomBookedSlotView[];
}

export interface RoomAvailabilityResponse {
  date: string;
  timezone: string;
  data: RoomAvailabilityItem[];
}

export interface AgencyVisitMemberView extends PublicVisitMemberView {
  anonymized_at: string | null;
}

export interface AgencyVisitEventView extends PublicVisitEventView {
  actor_user_id: string | null;
}

export interface AgencyVisitDetailResponse {
  data: AgencyVisitView;
  members: AgencyVisitMemberView[];
  events: AgencyVisitEventView[];
}

export interface AgencyRescheduleResponse extends AgencyVisitDetailResponse {
  warnings: ScheduleWarning[];
}

export interface UnmaskPiiResponse {
  visit_id: string;
  visit_code: string;
  visitor_phone: string | null;
  id_doc_type: IdDocType | null;
  id_doc_number: string | null;
  audit_log_id: string;
}

export interface DepartmentView {
  id: string;
  agency_id: string;
  parent_id: string | null;
  name: string;
  code: string;
  is_active: boolean;
  created_at: string;
  updated_at: string;
}

export interface LocationView {
  id: string;
  agency_id: string;
  name: string;
  address: string | null;
  has_kiosk_pin: boolean;
  is_active: boolean;
  created_at: string;
  updated_at: string;
}

export interface AgencyUserView {
  id: string;
  agency_id: string | null;
  department_id: string | null;
  role: UserRole;
  nip: string | null;
  email: string;
  full_name: string;
  job_title: string | null;
  sso_provider?: string | null;
  is_active: boolean;
  created_at: string;
  updated_at: string;
}

export interface AgencyHostOption {
  id: string;
  agency_id: string | null;
  department_id: string | null;
  role: UserRole;
  full_name: string;
  job_title: string | null;
}

export interface AgencySettingsView {
  id: string;
  slug: string;
  name: string;
  short_name: string;
  logo_object_key: string | null;
  letterhead_json: LetterheadJson;
  operating_hours_json: OperatingHoursJson;
  require_letter_for_group: boolean;
  use_visitor_badge: boolean;
  pii_retention_days: number;
  is_active: boolean;
  updated_at: string;
}

export interface NotificationView {
  id: string;
  agency_id: string;
  user_id: string | null;
  channel: string;
  template: string;
  payload_json: Record<string, unknown>;
  status: string;
  read_at: string | null;
  sent_at: string | null;
  created_at: string;
}

export interface NotificationListResponse {
  data: NotificationView[];
  unread_count: number;
}

export interface StatusCounts {
  submitted: number;
  approved: number;
  rejected: number;
  rescheduled: number;
  checked_in: number;
  checked_out: number;
  auto_closed_unreported: number;
  cancelled: number;
  expired: number;
}

export interface ReportPeriod {
  from: string | null;
  to: string | null;
  timezone: string;
}

export interface ReportAgencyHeader {
  id: string;
  slug: string;
  name: string;
  short_name: string;
}

export interface AgencyReportTotals {
  total_visits: number;
  total_planned_guests: number;
  total_actual_guests: number;
  scheduled_count: number;
  walk_in_count: number;
  individual_count: number;
  group_count: number;
  approved_or_attended_count: number;
  rejected_count: number;
  approval_rate_percent: number;
  auto_closed_unreported_count: number;
  anonymized_count: number;
}

export interface DepartmentReportItem {
  department_id: string;
  department_name: string;
  department_code: string;
  total_visits: number;
  scheduled_count: number;
  walk_in_count: number;
  total_actual_guests: number;
  auto_closed_unreported_count: number;
}

export interface LocationReportItem {
  location_id: string | null;
  location_name: string;
  total_visits: number;
}

export interface PurposeReportItem {
  purpose_category: string;
  total_visits: number;
}

export interface DailyReportItem {
  date: string;
  total_visits: number;
  scheduled_count: number;
  walk_in_count: number;
  checked_in_count: number;
  auto_closed_unreported_count: number;
}

export interface IkmSummaryCard {
  respondent_count: number;
  ikm_value: number;
  service_grade: string | null;
  service_label: string;
}

export interface IkmElementBreakdown {
  code: string;
  label: string;
  average_score: number;
  weighted_score: number;
}

export interface DepartmentIkmItem {
  department_id: string;
  department_name: string;
  department_code: string;
  respondent_count: number;
  ikm_value: number;
  service_grade: string | null;
  service_label: string;
}

export interface IkmFeedbackItem {
  department_name: string;
  ikm_value: number;
  service_grade: string;
  feedback_comment: string;
  submitted_channel: string;
  submitted_at: string;
}

export interface AgencyIkmReport {
  agency: ReportAgencyHeader;
  period: ReportPeriod;
  respondent_count: number;
  eligible_visit_count: number;
  response_rate_percent: number;
  nrr_weighted: number;
  ikm_value: number;
  service_grade: string | null;
  service_label: string;
  elements: IkmElementBreakdown[];
  by_department: DepartmentIkmItem[];
  recent_feedbacks: IkmFeedbackItem[];
}

export interface AgencyIkmOverviewItem {
  agency_id: string;
  slug: string;
  name: string;
  short_name: string;
  respondent_count: number;
  eligible_visit_count: number;
  response_rate_percent: number;
  ikm_value: number;
  service_grade: string | null;
  service_label: string;
}

export interface ParentIkmReport {
  period: ReportPeriod;
  respondent_count: number;
  eligible_visit_count: number;
  response_rate_percent: number;
  nrr_weighted: number;
  ikm_value: number;
  service_grade: string | null;
  service_label: string;
  elements: IkmElementBreakdown[];
  by_agency: AgencyIkmOverviewItem[];
}

export interface AgencyReportSummary {
  agency: ReportAgencyHeader;
  period: ReportPeriod;
  totals: AgencyReportTotals;
  ikm_summary: IkmSummaryCard;
  by_status: StatusCounts;
  by_department: DepartmentReportItem[];
  by_location: LocationReportItem[];
  by_purpose_category: PurposeReportItem[];
  daily_series: DailyReportItem[];
}

export interface ParentOverviewTotals {
  total_agencies: number;
  active_agencies: number;
  total_visits: number;
  scheduled_count: number;
  walk_in_count: number;
  scheduled_ratio_percent: number;
  walk_in_ratio_percent: number;
  individual_count: number;
  group_count: number;
  total_actual_guests: number;
  auto_closed_unreported_count: number;
  approval_rate_percent: number;
  anonymized_count: number;
}

export interface AgencyOverviewItem {
  agency_id: string;
  slug: string;
  name: string;
  short_name: string;
  is_active: boolean;
  total_visits: number;
  scheduled_count: number;
  walk_in_count: number;
  auto_closed_unreported_count: number;
  approved_or_attended_count: number;
  rejected_count: number;
  approval_rate_percent: number;
  total_actual_guests: number;
}

export interface ParentReportOverview {
  period: ReportPeriod;
  totals: ParentOverviewTotals;
  ikm_summary: IkmSummaryCard;
  by_status: StatusCounts;
  by_agency: AgencyOverviewItem[];
  daily_series: DailyReportItem[];
}

export interface ParentAgencyView {
  id: string;
  slug: string;
  name: string;
  short_name: string;
  logo_object_key: string | null;
  require_letter_for_group: boolean;
  use_visitor_badge: boolean;
  pii_retention_days: number;
  is_active: boolean;
  department_count: number;
  location_count: number;
  admin_count: number;
  created_at: string;
  updated_at: string;
}

export interface ParentAgencyAdminView {
  id: string;
  agency_id: string | null;
  nip: string | null;
  email: string;
  full_name: string;
  job_title: string | null;
  sso_provider?: string | null;
  is_active: boolean;
  created_at: string;
}

export interface ParentAgencyDetailResponse {
  data: ParentAgencyView;
  admins: ParentAgencyAdminView[];
}

export interface AuditLogView {
  id: string;
  agency_id: string | null;
  agency_name: string | null;
  agency_short_name: string | null;
  actor_user_id: string | null;
  actor_name: string | null;
  action: string;
  target_type: string;
  target_id: string | null;
  metadata_json: Record<string, unknown>;
  ip_address: string | null;
  user_agent: string | null;
  created_at: string;
}
