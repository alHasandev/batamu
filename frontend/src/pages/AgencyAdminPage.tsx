import { Image, untracked, signal, Text, View, type JSX } from "nsh";
import type { SelectItem } from "nsh/base";

import {
  agencyLogoUrl,
  agencyReportExportUrl,
  ApiError,
  createAgencyDepartment,
  createAgencyLocation,
  createAgencyMeetingRoom,
  createAgencyUser,
  deleteAgencyDepartment,
  deleteAgencyLocation,
  deleteAgencyMeetingRoom,
  deleteAgencyUser,
  getAgencyIkmReport,
  getAgencyReportSummary,
  getAgencyRoomAvailability,
  getAgencySettings,
  listAgencyDepartments,
  listAgencyLocations,
  listAgencyMeetingRooms,
  listAgencyUsers,
  listAgencyVisits,
  openExternalUrl,
  unmaskVisitPii,
  updateAgencyDepartment,
  updateAgencyLocation,
  updateAgencyMeetingRoom,
  updateAgencySettings,
  updateAgencyUser,
  uploadAgencyLogo,
} from "../api/client";
import type {
  AgencyIkmReport,
  AgencyReportSummary,
  AgencySettingsView,
  AgencyUserView,
  AgencyVisitView,
  DepartmentView,
  LocationView,
  MeetingRoomView,
  OperatingDayHours,
  RoomAvailabilityResponse,
  UnmaskPiiResponse,
  UserRole,
} from "../api/types";
import {
  AlertBanner,
  AppButton,
  AppInput,
  AppSelect,
  AppSwitch,
  Badge,
  Card,
  EmptyState,
  ModalDialog,
  SectionHeader,
  SegmentTabs,
  StatCard,
  VisitStatusBadge,
} from "../components/ui";
import { id } from "../i18n/id";
import { formatDateTimeId, formatTimeRangeId } from "../platform/format";
import { pickAgencyLogoFile } from "../platform/scanner";
import { currentUser } from "../state/session";

import { GuestBook } from "./GuestBook";

type AdminTab =
  | "logbook"
  | "stats"
  | "visits"
  | "departments"
  | "locations"
  | "rooms"
  | "users"
  | "settings";

const WEEKDAY_KEYS: Array<{ key: string; label: string }> = [
  { key: "mon", label: "Senin" },
  { key: "tue", label: "Selasa" },
  { key: "wed", label: "Rabu" },
  { key: "thu", label: "Kamis" },
  { key: "fri", label: "Jumat" },
  { key: "sat", label: "Sabtu" },
];

export function AgencyAdminPage(): JSX.Element {
  const user = () => currentUser();
  const isAgencyAdmin = () => user()?.role === "agency_admin";
  const hasAccess = () => {
    const u = user();
    return Boolean(u?.agency_id) && (u?.role === "agency_admin" || u?.role === "executive");
  };

  const activeTab = signal<AdminTab>("stats");
  const error = signal<string | null>(null);
  const feedback = signal<string | null>(null);

  // Lookups & master data
  const departments = signal<DepartmentView[]>([]);
  const locations = signal<LocationView[]>([]);
  const meetingRooms = signal<MeetingRoomView[]>([]);
  const roomAvailability = signal<RoomAvailabilityResponse | null>(null);
  const roomAvailDate = signal("");
  const users = signal<AgencyUserView[]>([]);
  const settings = signal<AgencySettingsView | null>(null);

  // Statistics & Export
  const reportFrom = signal("");
  const reportTo = signal("");
  const reportDeptId = signal<string | null>(null);
  const reportLocId = signal<string | null>(null);
  const reportKind = signal<string | null>(null);
  const reportSummary = signal<AgencyReportSummary | null>(null);
  const ikmReport = signal<AgencyIkmReport | null>(null);
  const reportError = signal<string | null>(null);
  const reportLoading = signal(false);

  // Visits & PII Unmask
  const visitsList = signal<AgencyVisitView[]>([]);
  const visitSearch = signal("");
  const visitsError = signal<string | null>(null);
  const visitsLoading = signal(false);
  const unmaskModalOpen = signal(false);
  const unmaskTarget = signal<AgencyVisitView | null>(null);
  const unmaskReason = signal("");
  const unmaskResult = signal<UnmaskPiiResponse | null>(null);
  const unmaskBusy = signal(false);
  const unmaskError = signal<string | null>(null);

  // Department CRUD modal
  const deptModalOpen = signal(false);
  const editingDept = signal<DepartmentView | null>(null);
  const deptName = signal("");
  const deptCode = signal("");
  const deptParentId = signal<string | null>(null);
  const deptActive = signal(true);
  const deptBusy = signal(false);
  const deptModalError = signal<string | null>(null);

  // Location CRUD modal
  const locModalOpen = signal(false);
  const editingLoc = signal<LocationView | null>(null);
  const locName = signal("");
  const locAddress = signal("");
  const locPin = signal("");
  const locClearPin = signal(false);
  const locActive = signal(true);
  const locBusy = signal(false);
  const locModalError = signal<string | null>(null);

  // Meeting Room CRUD modal
  const roomModalOpen = signal(false);
  const editingRoom = signal<MeetingRoomView | null>(null);
  const roomLocationId = signal<string | null>(null);
  const roomName = signal("");
  const roomCode = signal("");
  const roomFloor = signal("");
  const roomCapacity = signal("10");
  const roomFacilities = signal("");
  const roomVipOnly = signal(false);
  const roomActive = signal(true);
  const roomBusy = signal(false);
  const roomModalError = signal<string | null>(null);

  // User CRUD modal
  const userModalOpen = signal(false);
  const editingUser = signal<AgencyUserView | null>(null);
  const userFullName = signal("");
  const userEmail = signal("");
  const userNip = signal("");
  const userTitle = signal("");
  const userRole = signal<UserRole>("approver_host");
  const userDeptId = signal<string | null>(null);
  const userPassword = signal("");
  const userActive = signal(true);
  const userBusy = signal(false);
  const userModalError = signal<string | null>(null);

  // Settings form state
  const setAgencyName = signal("");
  const setShortName = signal("");
  const setHeader1 = signal("");
  const setHeader2 = signal("");
  const setAddress = signal("");
  const setTimezone = signal<string>("Asia/Jakarta");
  const setDays = signal<Record<string, OperatingDayHours>>({});
  const setRequireLetter = signal(true);
  const setUseBadge = signal(true);
  const setRetentionDays = signal("365");
  const settingsBusy = signal(false);

  async function loadReports(): Promise<void> {
    reportLoading.set(true);
    reportError.set(null);
    try {
      const [summary, ikm] = await Promise.all([
        getAgencyReportSummary({
          from: reportFrom().trim() || undefined,
          to: reportTo().trim() || undefined,
          department_id: reportDeptId(),
          location_id: reportLocId(),
          visit_kind: reportKind(),
        }),
        getAgencyIkmReport({
          from: reportFrom().trim() || undefined,
          to: reportTo().trim() || undefined,
          department_id: reportDeptId(),
        }),
      ]);
      reportSummary.set(summary);
      ikmReport.set(ikm);
    } catch (err) {
      reportError.set(
        err instanceof ApiError ? err.firstError() : "Gagal memuat ringkasan statistik OPD.",
      );
    } finally {
      reportLoading.set(false);
    }
  }

  async function loadAdminData(): Promise<void> {
    if (!hasAccess()) return;
    error.set(null);
    try {
      const [depts, locs] = await Promise.all([
        listAgencyDepartments(false),
        listAgencyLocations(false),
      ]);
      departments.set(depts);
      locations.set(locs);
      await loadReports();

      if (isAgencyAdmin()) {
        const [usrList, cfg, vList, roomsList, avail] = await Promise.all([
          listAgencyUsers(),
          getAgencySettings(),
          listAgencyVisits({ limit: 50 }),
          listAgencyMeetingRooms(),
          getAgencyRoomAvailability(),
        ]);
        users.set(usrList);
        visitsList.set(vList);
        meetingRooms.set(roomsList);
        roomAvailability.set(avail);
        roomAvailDate.set(avail.date);
        applySettingsToForm(cfg);
      }
    } catch (err) {
      error.set(
        err instanceof ApiError ? err.firstError() : "Gagal memuat data panel Admin OPD.",
      );
    }
  }

  function applySettingsToForm(cfg: AgencySettingsView): void {
    settings.set(cfg);
    setAgencyName.set(cfg.name);
    setShortName.set(cfg.short_name);
    setHeader1.set(cfg.letterhead_json?.header_line_1 ?? "");
    setHeader2.set(cfg.letterhead_json?.header_line_2 ?? "");
    setAddress.set(cfg.letterhead_json?.address ?? "");
    setTimezone.set(cfg.operating_hours_json?.timezone ?? "Asia/Jakarta");
    setDays.set({ ...(cfg.operating_hours_json?.days ?? {}) });
    setRequireLetter.set(cfg.require_letter_for_group);
    setUseBadge.set(cfg.use_visitor_badge);
    setRetentionDays.set(String(cfg.pii_retention_days));
  }

  untracked(() => {
    void loadAdminData();
  });

  // ---- Visits & Unmask PII ----
  async function loadVisitsTab(): Promise<void> {
    visitsLoading.set(true);
    visitsError.set(null);
    try {
      const list = await listAgencyVisits({
        search: visitSearch().trim() || undefined,
        limit: 80,
      });
      visitsList.set(list);
    } catch (err) {
      visitsError.set(
        err instanceof ApiError ? err.firstError() : "Gagal memuat daftar kunjungan.",
      );
    } finally {
      visitsLoading.set(false);
    }
  }

  async function handleConfirmUnmask(): Promise<void> {
    const target = unmaskTarget();
    if (!target) return;
    unmaskError.set(null);
    if (!unmaskReason().trim()) {
      unmaskError.set("Alasan keperluan operasional wajib diisi untuk catatan Audit Log.");
      return;
    }
    unmaskBusy.set(true);
    try {
      const res = await unmaskVisitPii(target.id, unmaskReason().trim());
      unmaskResult.set(res);
      feedback.set(`Akses PII untuk ${target.visit_code} berhasil dicatat dalam Audit Log.`);
    } catch (err) {
      unmaskError.set(
        err instanceof ApiError ? err.firstError() : "Gagal membuka data PII.",
      );
    } finally {
      unmaskBusy.set(false);
    }
  }

  // ---- Department CRUD ----
  function openCreateDept(): void {
    editingDept.set(null);
    deptName.set("");
    deptCode.set("");
    deptParentId.set(null);
    deptActive.set(true);
    deptModalError.set(null);
    deptModalOpen.set(true);
  }

  function openEditDept(d: DepartmentView): void {
    editingDept.set(d);
    deptName.set(d.name);
    deptCode.set(d.code);
    deptParentId.set(d.parent_id);
    deptActive.set(d.is_active);
    deptModalError.set(null);
    deptModalOpen.set(true);
  }

  async function handleSaveDept(): Promise<void> {
    deptModalError.set(null);
    if (!deptName().trim() || !deptCode().trim()) {
      deptModalError.set("Nama dan kode Unit Kerja wajib diisi.");
      return;
    }
    deptBusy.set(true);
    try {
      const ed = editingDept();
      if (ed) {
        await updateAgencyDepartment(ed.id, {
          name: deptName().trim(),
          code: deptCode().trim(),
          parent_id: deptParentId(),
          is_active: deptActive(),
        });
        feedback.set(`Unit Kerja ${deptName().trim()} berhasil diperbarui.`);
      } else {
        await createAgencyDepartment({
          name: deptName().trim(),
          code: deptCode().trim(),
          parent_id: deptParentId(),
          is_active: deptActive(),
        });
        feedback.set(`Unit Kerja ${deptName().trim()} berhasil ditambahkan.`);
      }
      deptModalOpen.set(false);
      departments.set(await listAgencyDepartments(false));
    } catch (err) {
      deptModalError.set(
        err instanceof ApiError ? err.firstError() : "Gagal menyimpan Unit Kerja.",
      );
    } finally {
      deptBusy.set(false);
    }
  }

  async function handleDeleteDept(d: DepartmentView): Promise<void> {
    error.set(null);
    try {
      await deleteAgencyDepartment(d.id);
      feedback.set(`Unit Kerja ${d.name} dihapus.`);
      departments.set(await listAgencyDepartments(false));
    } catch (err) {
      error.set(
        err instanceof ApiError ? err.firstError() : "Gagal menghapus Unit Kerja.",
      );
    }
  }

  // ---- Location CRUD ----
  function openCreateLoc(): void {
    editingLoc.set(null);
    locName.set("");
    locAddress.set("");
    locPin.set("");
    locClearPin.set(false);
    locActive.set(true);
    locModalError.set(null);
    locModalOpen.set(true);
  }

  function openEditLoc(l: LocationView): void {
    editingLoc.set(l);
    locName.set(l.name);
    locAddress.set(l.address ?? "");
    locPin.set("");
    locClearPin.set(false);
    locActive.set(l.is_active);
    locModalError.set(null);
    locModalOpen.set(true);
  }

  async function handleSaveLoc(): Promise<void> {
    locModalError.set(null);
    if (!locName().trim()) {
      locModalError.set("Nama Lokasi wajib diisi.");
      return;
    }
    locBusy.set(true);
    try {
      const ed = editingLoc();
      if (ed) {
        await updateAgencyLocation(ed.id, {
          name: locName().trim(),
          address: locAddress().trim() || null,
          kiosk_pin: locPin().trim() || undefined,
          clear_kiosk_pin: locClearPin(),
          is_active: locActive(),
        });
        feedback.set(`Lokasi ${locName().trim()} berhasil diperbarui.`);
      } else {
        await createAgencyLocation({
          name: locName().trim(),
          address: locAddress().trim() || null,
          kiosk_pin: locPin().trim() || null,
          is_active: locActive(),
        });
        feedback.set(`Lokasi ${locName().trim()} berhasil ditambahkan.`);
      }
      locModalOpen.set(false);
      locations.set(await listAgencyLocations(false));
    } catch (err) {
      locModalError.set(
        err instanceof ApiError ? err.firstError() : "Gagal menyimpan Lokasi.",
      );
    } finally {
      locBusy.set(false);
    }
  }

  async function handleDeleteLoc(l: LocationView): Promise<void> {
    error.set(null);
    try {
      await deleteAgencyLocation(l.id);
      feedback.set(`Lokasi ${l.name} dihapus.`);
      locations.set(await listAgencyLocations(false));
    } catch (err) {
      error.set(
        err instanceof ApiError ? err.firstError() : "Gagal menghapus Lokasi.",
      );
    }
  }

  // ---- Meeting Room CRUD ----
  async function reloadRoomsAndAvailability(): Promise<void> {
    const [roomsList, avail] = await Promise.all([
      listAgencyMeetingRooms(),
      getAgencyRoomAvailability({
        date: roomAvailDate().trim() || undefined,
      }),
    ]);
    meetingRooms.set(roomsList);
    roomAvailability.set(avail);
  }

  function openCreateRoom(): void {
    editingRoom.set(null);
    roomLocationId.set(locations()[0]?.id ?? null);
    roomName.set("");
    roomCode.set("");
    roomFloor.set("");
    roomCapacity.set("12");
    roomFacilities.set("Proyektor, Audio Konferensi");
    roomVipOnly.set(false);
    roomActive.set(true);
    roomModalError.set(null);
    roomModalOpen.set(true);
  }

  function openEditRoom(r: MeetingRoomView): void {
    editingRoom.set(r);
    roomLocationId.set(r.location_id);
    roomName.set(r.name);
    roomCode.set(r.code);
    roomFloor.set(r.floor_label ?? "");
    roomCapacity.set(String(r.capacity));
    roomFacilities.set(r.facilities.join(", "));
    roomVipOnly.set(r.is_vip_only);
    roomActive.set(r.is_active);
    roomModalError.set(null);
    roomModalOpen.set(true);
  }

  async function handleSaveRoom(): Promise<void> {
    roomModalError.set(null);
    if (!roomLocationId() || !roomName().trim() || !roomCode().trim()) {
      roomModalError.set("Lokasi, nama Ruang Rapat, dan kode wajib diisi.");
      return;
    }
    const cap = Number.parseInt(roomCapacity(), 10);
    if (!Number.isFinite(cap) || cap < 1) {
      roomModalError.set("Kapasitas minimal 1 orang.");
      return;
    }
    const facilities = roomFacilities()
      .split(",")
      .map((s) => s.trim())
      .filter((s) => s.length > 0);
    roomBusy.set(true);
    try {
      const ed = editingRoom();
      if (ed) {
        await updateAgencyMeetingRoom(ed.id, {
          location_id: roomLocationId()!,
          name: roomName().trim(),
          code: roomCode().trim().toUpperCase(),
          floor_label: roomFloor().trim() || null,
          capacity: cap,
          facilities,
          is_vip_only: roomVipOnly(),
          is_active: roomActive(),
        });
        feedback.set(`Ruang Rapat ${roomName().trim()} berhasil diperbarui.`);
      } else {
        await createAgencyMeetingRoom({
          location_id: roomLocationId()!,
          name: roomName().trim(),
          code: roomCode().trim().toUpperCase(),
          floor_label: roomFloor().trim() || null,
          capacity: cap,
          facilities,
          is_vip_only: roomVipOnly(),
          is_active: roomActive(),
        });
        feedback.set(`Ruang Rapat ${roomName().trim()} berhasil ditambahkan.`);
      }
      roomModalOpen.set(false);
      await reloadRoomsAndAvailability();
    } catch (err) {
      roomModalError.set(
        err instanceof ApiError ? err.firstError() : "Gagal menyimpan Ruang Rapat.",
      );
    } finally {
      roomBusy.set(false);
    }
  }

  async function handleDeleteRoom(r: MeetingRoomView): Promise<void> {
    error.set(null);
    try {
      await deleteAgencyMeetingRoom(r.id);
      feedback.set(`Ruang Rapat ${r.name} diperbarui/dihapus.`);
      await reloadRoomsAndAvailability();
    } catch (err) {
      error.set(
        err instanceof ApiError ? err.firstError() : "Gagal menghapus Ruang Rapat.",
      );
    }
  }

  // ---- Users CRUD ----
  function openCreateUser(): void {
    editingUser.set(null);
    userFullName.set("");
    userEmail.set("");
    userNip.set("");
    userTitle.set("");
    userRole.set("approver_host");
    userDeptId.set(null);
    userPassword.set("");
    userActive.set(true);
    userModalError.set(null);
    userModalOpen.set(true);
  }

  function openEditUser(u: AgencyUserView): void {
    editingUser.set(u);
    userFullName.set(u.full_name);
    userEmail.set(u.email);
    userNip.set(u.nip ?? "");
    userTitle.set(u.job_title ?? "");
    userRole.set(u.role);
    userDeptId.set(u.department_id);
    userPassword.set("");
    userActive.set(u.is_active);
    userModalError.set(null);
    userModalOpen.set(true);
  }

  async function handleSaveUser(): Promise<void> {
    userModalError.set(null);
    const ed = editingUser();
    if (!userFullName().trim() || !userEmail().trim()) {
      userModalError.set("Nama lengkap dan email pegawai wajib diisi.");
      return;
    }
    if (!ed && !userPassword()) {
      userModalError.set("Kata sandi wajib diisi saat membuat akun baru.");
      return;
    }
    userBusy.set(true);
    try {
      if (ed) {
        await updateAgencyUser(ed.id, {
          full_name: userFullName().trim(),
          email: userEmail().trim(),
          nip: userNip().trim() || null,
          job_title: userTitle().trim() || null,
          role: userRole(),
          department_id: userDeptId(),
          password: userPassword() || undefined,
          is_active: userActive(),
        });
        feedback.set(`Pegawai ${userFullName().trim()} berhasil diperbarui.`);
      } else {
        await createAgencyUser({
          full_name: userFullName().trim(),
          email: userEmail().trim(),
          nip: userNip().trim() || null,
          job_title: userTitle().trim() || null,
          role: userRole(),
          department_id: userDeptId(),
          password: userPassword(),
          is_active: userActive(),
        });
        feedback.set(`Pegawai ${userFullName().trim()} berhasil ditambahkan.`);
      }
      userModalOpen.set(false);
      users.set(await listAgencyUsers());
    } catch (err) {
      userModalError.set(
        err instanceof ApiError ? err.firstError() : "Gagal menyimpan data pegawai.",
      );
    } finally {
      userBusy.set(false);
    }
  }

  async function handleDeleteUser(u: AgencyUserView): Promise<void> {
    error.set(null);
    try {
      await deleteAgencyUser(u.id);
      feedback.set(`Pegawai ${u.full_name} dihapus.`);
      users.set(await listAgencyUsers());
    } catch (err) {
      error.set(
        err instanceof ApiError ? err.firstError() : "Gagal menghapus pegawai.",
      );
    }
  }

  // ---- Settings & Logo ----
  async function handleSaveSettings(): Promise<void> {
    error.set(null);
    feedback.set(null);
    const retention = Number.parseInt(setRetentionDays(), 10);
    if (!Number.isFinite(retention) || retention < 1 || retention > 3650) {
      error.set("Masa retensi PII harus antara 1 sampai 3650 hari.");
      return;
    }
    settingsBusy.set(true);
    try {
      const updated = await updateAgencySettings({
        name: setAgencyName().trim(),
        short_name: setShortName().trim(),
        letterhead_json: {
          header_line_1: setHeader1().trim(),
          header_line_2: setHeader2().trim(),
          address: setAddress().trim(),
        },
        operating_hours_json: {
          timezone: setTimezone(),
          days: setDays(),
        },
        require_letter_for_group: setRequireLetter(),
        use_visitor_badge: setUseBadge(),
        pii_retention_days: retention,
      });
      applySettingsToForm(updated);
      feedback.set("Pengaturan OPD dan kop surat berhasil disimpan.");
    } catch (err) {
      error.set(
        err instanceof ApiError ? err.firstError() : "Gagal menyimpan pengaturan OPD.",
      );
    } finally {
      settingsBusy.set(false);
    }
  }

  async function handleUploadLogo(): Promise<void> {
    error.set(null);
    feedback.set(null);
    try {
      const picked = await pickAgencyLogoFile();
      if (!picked) return;
      settingsBusy.set(true);
      const updated = await uploadAgencyLogo(picked.file);
      applySettingsToForm(updated);
      feedback.set("Logo OPD berhasil diperbarui dan akan tampil di portal & ekspor PDF.");
    } catch (err) {
      error.set(
        err instanceof ApiError
          ? err.firstError()
          : err instanceof Error
            ? err.message
            : "Gagal mengunggah logo OPD.",
      );
    } finally {
      settingsBusy.set(false);
    }
  }

  const tabsList = () => {
    const base = [{ key: "stats", label: id.admin.tabStats, testID: "admin-tab-stats" }];
    if (!isAgencyAdmin()) return base;
    return [
      ...base,
      { key: "logbook", label: "Buku Tamu", testID: "admin-tab-logbook" },
      { key: "visits", label: id.admin.tabVisits, testID: "admin-tab-visits" },
      { key: "departments", label: id.admin.tabDepartments, testID: "admin-tab-depts" },
      { key: "locations", label: id.admin.tabLocations, testID: "admin-tab-locs" },
      { key: "rooms", label: id.admin.tabRooms, testID: "admin-tab-rooms" },
      { key: "users", label: id.admin.tabUsers, testID: "admin-tab-users" },
      { key: "settings", label: id.admin.tabSettings, testID: "admin-tab-settings" },
    ];
  };

  const deptItems = (): SelectItem[] =>
    departments().map((d) => ({ value: d.id, title: `${d.code} — ${d.name}` }));
  const locItems = (): SelectItem[] =>
    locations().map((l) => ({ value: l.id, title: l.name }));

  const currentExportFilters = () => ({
    from: reportFrom().trim() || undefined,
    to: reportTo().trim() || undefined,
    department_id: reportDeptId(),
    location_id: reportLocId(),
    visit_kind: reportKind(),
  });

  return (
    <View class="gap-5">
      <If
        when={hasAccess()}
        else={
          <AlertBanner
            tone="danger"
            title="Akses Ditolak"
            message="Halaman ini hanya dapat diakses oleh Admin OPD atau Pimpinan OPD."
          />
        }
      >
        <Card>
          <SectionHeader
            title={isAgencyAdmin() ? id.admin.title : "Laporan kunjungan OPD"}
            subtitle={
              user()?.agency
                ? `${user()?.agency?.short_name} — ${user()?.agency?.name}`
                : undefined
            }
          />
          <If when={isAgencyAdmin()}>
            <SegmentTabs
              tabs={tabsList()}
              activeKey={activeTab()}
              onSelect={(k) => activeTab.set(k as AdminTab)}
            />
          </If>
        </Card>

        <If when={Boolean(error())}>
          <AlertBanner tone="danger" message={error() ?? ""} onDismiss={() => error.set(null)} />
        </If>
        <If when={Boolean(feedback())}>
          <AlertBanner
            tone="success"
            message={feedback() ?? ""}
            onDismiss={() => feedback.set(null)}
          />
        </If>

        <If when={isAgencyAdmin() && activeTab() === "logbook"}>
          <GuestBook departments={deptItems()} />
        </If>

        {/* TAB 1: STATISTIK & EKSPOR */}
        <If when={activeTab() === "stats"}>
          <Card>
            <SectionHeader title="Periode dan ekspor laporan" />
            <View class="flex-row flex-wrap gap-2">
              <AppButton
                testID="admin-export-csv"
                label={id.admin.exportCsv}
                variant="secondary"
                size="sm"
                onPress={() =>
                  void openExternalUrl(
                    agencyReportExportUrl("csv", currentExportFilters()),
                  )
                }
              />
              <AppButton
                testID="admin-export-xlsx"
                label={id.admin.exportXlsx}
                variant="secondary"
                size="sm"
                onPress={() =>
                  void openExternalUrl(
                    agencyReportExportUrl("xlsx", currentExportFilters()),
                  )
                }
              />
              <AppButton
                testID="admin-export-pdf"
                label={id.admin.exportPdf}
                size="sm"
                onPress={() =>
                  void openExternalUrl(
                    agencyReportExportUrl("pdf", currentExportFilters()),
                  )
                }
              />
            </View>

            <View class="flex-row flex-wrap items-end gap-3">
              <AppInput
                label="Dari Tanggal"
                value={reportFrom()}
                placeholder="YYYY-MM-DD"
                onChange={(v) => reportFrom.set(v)}
                class="w-[140px]"
              />
              <AppInput
                label="Sampai Tanggal"
                value={reportTo()}
                placeholder="YYYY-MM-DD"
                onChange={(v) => reportTo.set(v)}
                class="w-[140px]"
              />
              <AppSelect
                label={id.glossary.department}
                cleanable
                items={deptItems()}
                value={reportDeptId()}
                placeholder="Semua Unit Kerja"
                onChange={(v) => reportDeptId.set(v)}
                class="flex-1 min-w-[180px]"
              />
              <AppSelect
                label={id.glossary.location}
                cleanable
                items={locItems()}
                value={reportLocId()}
                placeholder="Semua Lokasi"
                onChange={(v) => reportLocId.set(v)}
                class="flex-1 min-w-[160px]"
              />
              <AppSelect
                label="Jenis Kunjungan"
                cleanable
                items={[
                  { value: "scheduled", title: id.visitKinds.scheduled! },
                  { value: "walk_in", title: id.visitKinds.walk_in! },
                ]}
                value={reportKind()}
                placeholder="Semua Jenis"
                onChange={(v) => reportKind.set(v)}
                class="w-[170px]"
              />
              <AppButton
                testID="admin-apply-report-filters"
                label="Terapkan Filter"
                onPress={() => void loadReports()}
              />
            </View>
          </Card>

          <If when={Boolean(reportError())}>
            <AlertBanner tone="danger" message={reportError() ?? ""} />
          </If>
          <If when={reportLoading()}>
            <Card>
              <Text class="text-sm text-slate-500">{id.common.loading}</Text>
            </Card>
          </If>

          <If when={!reportLoading() && !reportError() && Boolean(reportSummary())}>
            <View class="flex-row flex-wrap gap-3">
              <StatCard
                label="Total Kunjungan"
                value={reportSummary()?.totals.total_visits ?? 0}
                hint={`Terjadwal ${reportSummary()?.totals.scheduled_count ?? 0} · Langsung ${reportSummary()?.totals.walk_in_count ?? 0}`}
                tone="navy"
              />
              <StatCard
                label="Total Tamu Aktual"
                value={reportSummary()?.totals.total_actual_guests ?? 0}
                hint={`Direncanakan ${reportSummary()?.totals.total_planned_guests ?? 0} orang`}
                tone="emerald"
              />
              <StatCard
                label="Tingkat Persetujuan"
                value={`${reportSummary()?.totals.approval_rate_percent ?? 0}%`}
                hint={`Disetujui ${reportSummary()?.totals.approved_or_attended_count ?? 0} · Ditolak ${reportSummary()?.totals.rejected_count ?? 0}`}
                tone="sky"
              />
              <StatCard
                label="Tutup Otomatis EOD"
                value={reportSummary()?.totals.auto_closed_unreported_count ?? 0}
                hint={`Teranonimkan UU PDP: ${reportSummary()?.totals.anonymized_count ?? 0}`}
                tone="amber"
              />
              <StatCard
                label="Indeks Kepuasan (IKM)"
                value={
                  reportSummary()?.ikm_summary.respondent_count
                    ? reportSummary()!.ikm_summary.ikm_value.toFixed(2)
                    : "-"
                }
                hint={
                  reportSummary()?.ikm_summary.service_grade
                    ? `Mutu ${reportSummary()?.ikm_summary.service_grade} (${reportSummary()?.ikm_summary.service_label}) · ${reportSummary()?.ikm_summary.respondent_count} responden`
                    : "Belum ada responden survei"
                }
                tone="emerald"
              />
            </View>

            <If when={Boolean(ikmReport())}>
              <Card>
                <SectionHeader
                  title="Rekap Survei Kepuasan Masyarakat (IKM — PermenPANRB 14/2017)"
                  subtitle={`Responden: ${ikmReport()?.respondent_count ?? 0} dari ${ikmReport()?.eligible_visit_count ?? 0} kunjungan selesai (${ikmReport()?.response_rate_percent ?? 0}%) · NRR Tertimbang: ${ikmReport()?.nrr_weighted.toFixed(3) ?? "0.000"}`}
                  right={
                    <If when={Boolean(ikmReport()?.service_grade)}>
                      <Badge
                        label={`IKM ${ikmReport()?.ikm_value.toFixed(2)} · Mutu ${ikmReport()?.service_grade} (${ikmReport()?.service_label})`}
                        tone="success"
                      />
                    </If>
                  }
                />
                <View class="flex-row flex-wrap gap-5">
                  <View class="flex-1 min-w-[290px] gap-2">
                    <Text class="text-xs font-bold text-slate-700">Nilai Rata-Rata 9 Unsur Pelayanan</Text>
                    <Each of={ikmReport()?.elements ?? []}>
                      {(el) => (
                        <View class="flex-row flex-wrap items-center justify-between border-b border-slate-100 pb-1.5 gap-2">
                          <Text class="text-xs text-slate-800 flex-1">
                            {el().code}. {el().label}
                          </Text>
                          <Text class="text-xs font-bold text-[#0f2d52]">
                            {el().average_score.toFixed(2)} (tertimbang {el().weighted_score.toFixed(3)})
                          </Text>
                        </View>
                      )}
                    </Each>
                  </View>

                  <View class="flex-1 min-w-[260px] gap-2">
                    <Text class="text-xs font-bold text-slate-700">
                      IKM per {id.glossary.department} & Saran Tamu (Tanpa PII)
                    </Text>
                    <Each of={ikmReport()?.by_department ?? []}>
                      {(d) => (
                        <View class="flex-row flex-wrap items-center justify-between border-b border-slate-100 pb-1.5 gap-2">
                          <Text class="text-xs text-slate-800">
                            {d().department_code} — {d().department_name} ({d().respondent_count})
                          </Text>
                          <Badge
                            label={`${d().ikm_value.toFixed(2)} (${d().service_grade ?? "-"})`}
                            tone="info"
                          />
                        </View>
                      )}
                    </Each>
                    <If when={(ikmReport()?.recent_feedbacks.length ?? 0) > 0}>
                      <Text class="text-xs font-bold text-slate-700 pt-2">Masukan Terbaru</Text>
                      <Each of={ikmReport()?.recent_feedbacks ?? []}>
                        {(fb) => (
                          <View class="rounded-lg border border-slate-200 bg-slate-50 p-2.5 gap-0.5">
                            <View class="flex-row flex-wrap items-center justify-between gap-2">
                              <Text class="text-[11px] font-bold text-slate-800">{fb().department_name}</Text>
                              <Badge label={`Mutu ${fb().service_grade}`} tone="neutral" />
                            </View>
                            <Text class="text-xs text-slate-700">"{fb().feedback_comment}"</Text>
                          </View>
                        )}
                      </Each>
                    </If>
                  </View>
                </View>
              </Card>
            </If>

            <View class="flex-row flex-wrap gap-5">
              <Card class="flex-1 min-w-[290px]">
                <SectionHeader title={`Rekap per ${id.glossary.department}`} />
                <If when={(reportSummary()?.by_department.length ?? 0) === 0}>
                  <EmptyState title={id.common.noData} />
                </If>
                <Each of={reportSummary()?.by_department ?? []}>
                  {(row) => (
                    <View class="flex-row flex-wrap items-center justify-between border-b border-slate-100 pb-2">
                      <View class="flex-1">
                        <Text class="text-xs font-bold text-slate-900">
                          {row().department_code} — {row().department_name}
                        </Text>
                        <Text class="text-[11px] text-slate-500">
                          Terjadwal {row().scheduled_count} · Walk-in {row().walk_in_count}
                        </Text>
                      </View>
                      <Badge label={`${row().total_visits} kunjungan`} tone="info" />
                    </View>
                  )}
                </Each>
              </Card>

              <Card class="flex-1 min-w-[290px]">
                <SectionHeader title="Rekap Kategori Keperluan & Lokasi" />
                <Text class="text-xs font-bold text-slate-700">Berdasarkan Keperluan</Text>
                <Each of={reportSummary()?.by_purpose_category ?? []}>
                  {(p) => (
                    <View class="flex-row flex-wrap items-center justify-between border-b border-slate-100 pb-1.5">
                      <Text class="text-xs text-slate-800">{p().purpose_category}</Text>
                      <Text class="text-xs font-bold text-[#0f2d52]">{p().total_visits}</Text>
                    </View>
                  )}
                </Each>
                <Text class="text-xs font-bold text-slate-700 pt-2">
                  Berdasarkan {id.glossary.location}
                </Text>
                <Each of={reportSummary()?.by_location ?? []}>
                  {(loc) => (
                    <View class="flex-row flex-wrap items-center justify-between border-b border-slate-100 pb-1.5">
                      <Text class="text-xs text-slate-800">{loc().location_name}</Text>
                      <Text class="text-xs font-bold text-[#0f2d52]">{loc().total_visits}</Text>
                    </View>
                  )}
                </Each>
              </Card>
            </View>
          </If>
        </If>

        {/* TAB 2: KUNJUNGAN & AUDIT UNMASK PII */}
        <If when={isAgencyAdmin() && activeTab() === "visits"}>
          <Card>
            <SectionHeader
              title="Daftar Kunjungan & Pembukaan Data Pribadi (Unmask PII)"
              subtitle="Nomor telepon dan nomor identitas selalu tersamarkan. Pembukaan penuh wajib disertai alasan resmi dan tercatat pada Audit Log."
            />
            <View class="flex-row flex-wrap items-end gap-3">
              <AppInput
                testID="admin-visits-search"
                placeholder="Cari Kode Kunjungan atau nama Tamu..."
                value={visitSearch()}
                onChange={(v) => visitSearch.set(v)}
                onSubmit={() => void loadVisitsTab()}
                class="flex-1 min-w-[240px]"
              />
              <AppButton label={id.common.search} onPress={() => void loadVisitsTab()} />
            </View>

            <If when={Boolean(visitsError())}>
              <AlertBanner tone="danger" message={visitsError() ?? ""} />
            </If>
            <If when={visitsLoading()}>
              <Text class="text-xs text-slate-500">{id.common.loading}</Text>
            </If>
            <If when={!visitsLoading() && !visitsError() && visitsList().length === 0}>
              <EmptyState title={id.common.noData} />
            </If>

            <View class="gap-3">
              <Each of={!visitsLoading() && !visitsError() ? visitsList() : []}>
                {(v) => (
                  <View class="rounded-xl border border-slate-300 bg-slate-50/70 p-4 flex-row flex-wrap items-center justify-between gap-3">
                    <View class="gap-1 flex-1 min-w-[240px]">
                      <View class="flex-row flex-wrap items-center gap-2">
                        <Text class="text-xs font-bold text-[#0f2d52]">{v().visit_code}</Text>
                        <VisitStatusBadge status={v().status} />
                        <If when={Boolean(v().anonymized_at)}>
                          <Badge label="Teranonimkan UU PDP" tone="neutral" />
                        </If>
                      </View>
                      <Text class="text-sm font-bold text-slate-900">
                        {v().visitor_name}
                        {v().visitor_origin ? ` · ${v().visitor_origin}` : ""}
                      </Text>
                      <Text class="text-xs text-slate-600">
                        Telp: {v().visitor_phone_masked ?? "-"} · Identitas:{" "}
                        {v().id_doc_number_masked ?? "-"} · Jadwal:{" "}
                        {formatTimeRangeId(v().scheduled_start_at, v().scheduled_end_at)}
                      </Text>
                    </View>
                    <AppButton
                      testID={`admin-unmask-${v().visit_code}`}
                      label={id.admin.unmaskButton}
                      variant="warning"
                      size="sm"
                      disabled={Boolean(v().anonymized_at)}
                      onPress={() => {
                        unmaskTarget.set(v());
                        unmaskReason.set("");
                        unmaskResult.set(null);
                        unmaskError.set(null);
                        unmaskModalOpen.set(true);
                      }}
                    />
                  </View>
                )}
              </Each>
            </View>
          </Card>
        </If>

        {/* TAB 3: UNIT KERJA CRUD */}
        <If when={isAgencyAdmin() && activeTab() === "departments"}>
          <Card>
            <SectionHeader
              title={`Kelola ${id.glossary.department}`}
              right={
                <AppButton
                  testID="admin-add-dept-btn"
                  label={`Tambah ${id.glossary.department}`}
                  size="sm"
                  onPress={openCreateDept}
                />
              }
            />
            <If when={departments().length === 0}>
              <EmptyState title={`Belum ada ${id.glossary.department} terdaftar.`} />
            </If>
            <View class="gap-2.5">
              <Each of={departments()}>
                {(d) => (
                  <View class="rounded-xl border border-slate-200 bg-slate-50 p-3.5 flex-row flex-wrap items-center justify-between gap-3">
                    <View class="gap-0.5 flex-1 min-w-[220px]">
                      <View class="flex-row items-center gap-2">
                        <Text class="flex-1 text-sm font-bold text-slate-900">
                          {d().code} — {d().name}
                        </Text>
                        <Badge
                          label={d().is_active ? id.common.active : id.common.inactive}
                          tone={d().is_active ? "success" : "neutral"}
                        />
                      </View>
                    </View>
                    <View class="flex-row flex-wrap gap-2">
                      <AppButton
                        label={id.common.edit}
                        variant="secondary"
                        size="sm"
                        onPress={() => openEditDept(d())}
                      />
                      <AppButton
                        label={id.common.delete}
                        variant="danger"
                        size="sm"
                        onPress={() => void handleDeleteDept(d())}
                      />
                    </View>
                  </View>
                )}
              </Each>
            </View>
          </Card>
        </If>

        {/* TAB 4: LOKASI & PIN KIOSK CRUD */}
        <If when={isAgencyAdmin() && activeTab() === "locations"}>
          <Card>
            <SectionHeader
              title={`Kelola ${id.glossary.location} & PIN Kiosk`}
              right={
                <AppButton
                  testID="admin-add-loc-btn"
                  label={`Tambah ${id.glossary.location}`}
                  size="sm"
                  onPress={openCreateLoc}
                />
              }
            />
            <If when={locations().length === 0}>
              <EmptyState title={`Belum ada ${id.glossary.location} terdaftar.`} />
            </If>
            <View class="gap-2.5">
              <Each of={locations()}>
                {(l) => (
                  <View class="rounded-xl border border-slate-200 bg-slate-50 p-3.5 flex-row flex-wrap items-center justify-between gap-3">
                    <View class="gap-1 flex-1 min-w-[220px]">
                      <View class="flex-row flex-wrap items-center gap-2">
                        <Text class="text-sm font-bold text-slate-900">{l().name}</Text>
                        <Badge
                          label={l().is_active ? id.common.active : id.common.inactive}
                          tone={l().is_active ? "success" : "neutral"}
                        />
                        <Badge
                          label={l().has_kiosk_pin ? "PIN Kiosk Aktif" : "Belum Ada PIN Kiosk"}
                          tone={l().has_kiosk_pin ? "info" : "warning"}
                        />
                      </View>
                      <Text class="text-xs text-slate-600">{l().address ?? "-"}</Text>
                    </View>
                    <View class="flex-row flex-wrap gap-2">
                      <AppButton
                        label={id.common.edit}
                        variant="secondary"
                        size="sm"
                        onPress={() => openEditLoc(l())}
                      />
                      <AppButton
                        label={id.common.delete}
                        variant="danger"
                        size="sm"
                        onPress={() => void handleDeleteLoc(l())}
                      />
                    </View>
                  </View>
                )}
              </Each>
            </View>
          </Card>
        </If>

        {/* TAB 4B: RUANG RAPAT & KETERSEDIAAN */}
        <If when={isAgencyAdmin() && activeTab() === "rooms"}>
          <Card>
            <SectionHeader
              title={`Kelola ${id.glossary.meetingRoom}`}
              subtitle="Atur daftar ruang rapat per Lokasi, kapasitas, fasilitas, dan ruang khusus Tamu VIP."
              right={
                <AppButton
                  testID="admin-add-room-btn"
                  label={`Tambah ${id.glossary.meetingRoom}`}
                  size="sm"
                  onPress={openCreateRoom}
                />
              }
            />
            <If when={meetingRooms().length === 0}>
              <EmptyState title={`Belum ada ${id.glossary.meetingRoom} terdaftar.`} />
            </If>
            <View class="gap-2.5">
              <Each of={meetingRooms()}>
                {(r) => (
                  <View class="rounded-xl border border-slate-200 bg-slate-50 p-3.5 flex-row flex-wrap items-center justify-between gap-3">
                    <View class="gap-1 flex-1 min-w-[230px]">
                      <View class="flex-row flex-wrap items-center gap-2">
                        <Text class="flex-1 text-sm font-bold text-slate-900">
                          {r().code} — {r().name}
                        </Text>
                        <Badge
                          label={r().is_active ? id.common.active : id.common.inactive}
                          tone={r().is_active ? "success" : "neutral"}
                        />
                        <If when={r().is_vip_only}>
                          <Badge label="Khusus VIP" tone="warning" />
                        </If>
                      </View>
                      <Text class="text-xs text-slate-600">
                        {r().location_name ?? "Lokasi"}
                        {r().floor_label ? ` · ${r().floor_label}` : ""} · Kapasitas {r().capacity} orang
                      </Text>
                      <If when={r().facilities.length > 0}>
                        <Text class="text-[11px] text-slate-500">
                          Fasilitas: {r().facilities.join(", ")}
                        </Text>
                      </If>
                    </View>
                    <View class="flex-row flex-wrap gap-2">
                      <AppButton
                        label={id.common.edit}
                        variant="secondary"
                        size="sm"
                        onPress={() => openEditRoom(r())}
                      />
                      <AppButton
                        label={id.common.delete}
                        variant="danger"
                        size="sm"
                        onPress={() => void handleDeleteRoom(r())}
                      />
                    </View>
                  </View>
                )}
              </Each>
            </View>
          </Card>

          <Card>
            <SectionHeader
              title="Jadwal Pemakaian Ruang Rapat Harian"
              right={
                <View class="flex-row items-end gap-2">
                  <AppInput
                    value={roomAvailDate()}
                    placeholder="YYYY-MM-DD"
                    onChange={(v) => roomAvailDate.set(v)}
                    class="w-[140px]"
                  />
                  <AppButton
                    label="Cek Jadwal"
                    size="sm"
                    variant="secondary"
                    onPress={() => void reloadRoomsAndAvailability()}
                  />
                </View>
              }
            />
            <View class="gap-2.5">
              <Each of={roomAvailability()?.data ?? []}>
                {(item) => (
                  <View class="rounded-xl border border-slate-200 bg-slate-50/70 p-3 gap-1.5">
                    <Text class="text-xs font-bold text-[#0f2d52]">
                      {item().room.name} ({item().room.code})
                    </Text>
                    <If
                      when={item().booked_slots.length > 0}
                      else={<Text class="text-[11px] text-emerald-700">Tersedia sepanjang hari.</Text>}
                    >
                      <Each of={item().booked_slots}>
                        {(slot) => (
                          <View class="flex-row flex-wrap items-center gap-2">
                            <Badge label={slot().visit_code} tone={slot().is_vip ? "warning" : "info"} />
                            <Text class="text-xs text-slate-700">
                              {formatTimeRangeId(slot().scheduled_start_at, slot().scheduled_end_at)} ·{" "}
                              {slot().purpose_category}
                            </Text>
                          </View>
                        )}
                      </Each>
                    </If>
                  </View>
                )}
              </Each>
            </View>
          </Card>
        </If>

        {/* TAB 5: PEGAWAI OPD CRUD */}
        <If when={isAgencyAdmin() && activeTab() === "users"}>
          <Card>
            <SectionHeader
              title="Kelola Pegawai & Akun Akses OPD"
              right={
                <AppButton
                  testID="admin-add-user-btn"
                  label="Tambah Pegawai"
                  size="sm"
                  onPress={openCreateUser}
                />
              }
            />
            <View class="gap-2.5">
              <Each of={users()}>
                {(u) => (
                  <View class="rounded-xl border border-slate-200 bg-slate-50 p-3.5 flex-row flex-wrap items-center justify-between gap-3">
                    <View class="gap-0.5 flex-1 min-w-[240px]">
                      <View class="flex-row flex-wrap items-center gap-2">
                        <Text class="text-sm font-bold text-slate-900">{u().full_name}</Text>
                        <Badge label={id.roles[u().role] ?? u().role} tone="info" />
                        <Badge
                          label={u().is_active ? id.common.active : id.common.inactive}
                          tone={u().is_active ? "success" : "neutral"}
                        />
                      </View>
                      <Text class="text-xs text-slate-600">
                        {u().email}
                        {u().nip ? ` · NIP ${u().nip}` : ""}
                        {u().job_title ? ` · ${u().job_title}` : ""}
                      </Text>
                    </View>
                    <View class="flex-row flex-wrap gap-2">
                      <AppButton
                        label={id.common.edit}
                        variant="secondary"
                        size="sm"
                        onPress={() => openEditUser(u())}
                      />
                      <AppButton
                        label={id.common.delete}
                        variant="danger"
                        size="sm"
                        disabled={u().id === user()?.id}
                        onPress={() => void handleDeleteUser(u())}
                      />
                    </View>
                  </View>
                )}
              </Each>
            </View>
          </Card>
        </If>

        {/* TAB 6: PENGATURAN & KOP OPD */}
        <If when={isAgencyAdmin() && activeTab() === "settings"}>
          <Card>
            <SectionHeader title="Identitas, Logo & Kop Surat Resmi OPD" />
            <View class="flex-row flex-wrap items-center gap-4 rounded-xl bg-slate-50 border border-slate-200 p-4">
              <If
                when={Boolean(settings()?.logo_object_key)}
                else={
                  <View class="w-16 h-16 rounded-xl bg-[#0f2d52] items-center justify-center">
                    <Text class="text-sm font-bold text-white">
                      {setShortName().slice(0, 4)}
                    </Text>
                  </View>
                }
              >
                <Image
                  src={agencyLogoUrl(settings()?.slug ?? "")}
                  class="w-16 h-16 rounded-xl border border-slate-300 bg-white"
                />
              </If>
              <View class="flex-1 gap-1.5">
                <Text class="text-xs font-semibold text-slate-700">
                  Logo Kop Surat & Direktori Publik
                </Text>
                <AppButton
                  testID="admin-upload-logo-btn"
                  label={id.admin.uploadLogoBtn}
                  variant="secondary"
                  size="sm"
                  busy={settingsBusy()}
                  onPress={() => void handleUploadLogo()}
                />
              </View>
            </View>

            <View class="flex-row flex-wrap gap-4">
              <AppInput
                label="Nama Resmi OPD"
                required
                value={setAgencyName()}
                onChange={(v) => setAgencyName.set(v)}
                class="flex-1 min-w-[240px]"
              />
              <AppInput
                label="Nama Singkat"
                required
                value={setShortName()}
                onChange={(v) => setShortName.set(v)}
                class="w-[180px]"
              />
            </View>
            <View class="flex-row flex-wrap gap-4">
              <AppInput
                label="Kop Baris 1 (Pemerintah Induk)"
                value={setHeader1()}
                onChange={(v) => setHeader1.set(v)}
                class="flex-1 min-w-[220px]"
              />
              <AppInput
                label="Kop Baris 2 (Nama Instansi)"
                value={setHeader2()}
                onChange={(v) => setHeader2.set(v)}
                class="flex-1 min-w-[220px]"
              />
            </View>
            <AppInput
              label="Alamat Lengkap Kantor OPD"
              value={setAddress()}
              onChange={(v) => setAddress.set(v)}
            />

            <SectionHeader title="Kebijakan Operasional & Retensi UU PDP" />
            <View class="flex-row flex-wrap gap-4 items-center">
              <AppSelect
                label="Zona Waktu OPD"
                items={[
                  { value: "Asia/Jakarta", title: "WIB (Asia/Jakarta)" },
                  { value: "Asia/Makassar", title: "WITA (Asia/Makassar)" },
                  { value: "Asia/Jayapura", title: "WIT (Asia/Jayapura)" },
                ]}
                value={setTimezone()}
                onChange={(v) => setTimezone.set(v || "Asia/Jakarta")}
                class="w-[220px]"
              />
              <AppInput
                testID="admin-retention-days"
                label="Retensi Data PII (Hari)"
                keyboardType="numeric"
                value={setRetentionDays()}
                onChange={(v) => setRetentionDays.set(v)}
                class="w-[180px]"
              />
            </View>

            <View class="gap-2 rounded-xl border border-slate-200 bg-slate-50 p-3.5">
              <Text class="text-xs font-bold text-slate-800">
                Jam Operasional Layanan (HH:MM)
              </Text>
              <Each of={WEEKDAY_KEYS}>
                {(day) => {
                  const slot = () => setDays()[day().key] ?? { open: "", close: "" };
                  const updateDay = (patch: Partial<OperatingDayHours>) => {
                    const next = { ...setDays() };
                    const cur = next[day().key] ?? { open: "08:00", close: "16:00" };
                    next[day().key] = { ...cur, ...patch };
                    setDays.set(next);
                  };
                  return (
                    <View class="flex-row flex-wrap items-center gap-3">
                      <Text class="text-xs font-semibold text-slate-700 w-[70px]">
                        {day().label}
                      </Text>
                      <AppInput
                        placeholder="08:00"
                        value={slot().open}
                        onChange={(v) => updateDay({ open: v })}
                        class="w-[110px]"
                      />
                      <Text class="text-xs text-slate-500">s/d</Text>
                      <AppInput
                        placeholder="16:00"
                        value={slot().close}
                        onChange={(v) => updateDay({ close: v })}
                        class="w-[110px]"
                      />
                    </View>
                  );
                }}
              </Each>
            </View>

            <View class="gap-3 pt-1">
              <AppSwitch
                checked={setRequireLetter()}
                label="Wajibkan surat untuk rombongan"
                onChange={(v) => setRequireLetter.set(v)}
              />
              <AppSwitch
                checked={setUseBadge()}
                label={`Catat nomor ${id.glossary.visitorBadge} saat check-in`}
                onChange={(v) => setUseBadge.set(v)}
              />
            </View>

            <View class="flex-row justify-end pt-2">
              <AppButton
                testID="admin-save-settings-btn"
                label="Simpan Pengaturan OPD"
                busy={settingsBusy()}
                onPress={() => void handleSaveSettings()}
              />
            </View>
          </Card>
        </If>

        {/* MODAL: UNMASK PII */}
        <ModalDialog
          open={unmaskModalOpen()}
          title={id.admin.unmaskDialogTitle}
          subtitle={unmaskTarget()?.visit_code}
          onClose={() => unmaskModalOpen.set(false)}
          footer={
            <>
              <AppButton
                label={id.common.close}
                variant="secondary"
                onPress={() => unmaskModalOpen.set(false)}
              />
              <If when={!unmaskResult()}>
                <AppButton
                  testID="admin-confirm-unmask-btn"
                  label={id.admin.unmaskButton}
                  variant="warning"
                  busy={unmaskBusy()}
                  onPress={() => void handleConfirmUnmask()}
                />
              </If>
            </>
          }
        >
          <AlertBanner tone="warning" message={id.admin.unmaskWarning} />
          <If when={Boolean(unmaskError())}>
            <AlertBanner tone="danger" message={unmaskError() ?? ""} />
          </If>
          <If
            when={Boolean(unmaskResult())}
            else={
              <AppInput
                testID="admin-unmask-reason-input"
                label={id.admin.unmaskReasonLabel}
                required
                multiline
                value={unmaskReason()}
                placeholder="Contoh: Verifikasi darurat identitas Tamu di Pos Satpam"
                onChange={(v) => unmaskReason.set(v)}
              />
            }
          >
            <View class="rounded-xl border border-emerald-300 bg-emerald-50 p-4 gap-2">
              <Text class="text-xs font-bold text-emerald-900">
                Data Pribadi Lengkap (Tercatat pada Audit Log #{unmaskResult()?.audit_log_id})
              </Text>
              <Text class="text-sm font-semibold text-slate-900">
                Nomor Telepon: {unmaskResult()?.visitor_phone ?? "-"}
              </Text>
              <Text class="text-sm font-semibold text-slate-900">
                Identitas ({unmaskResult()?.id_doc_type ?? "-"}):{" "}
                {unmaskResult()?.id_doc_number ?? "-"}
              </Text>
            </View>
          </If>
        </ModalDialog>

        {/* MODAL: DEPARTMENT */}
        <ModalDialog
          open={deptModalOpen()}
          title={editingDept() ? `Ubah ${id.glossary.department}` : `Tambah ${id.glossary.department}`}
          onClose={() => deptModalOpen.set(false)}
          footer={
            <>
              <AppButton
                label={id.common.cancel}
                variant="secondary"
                onPress={() => deptModalOpen.set(false)}
              />
              <AppButton
                testID="admin-save-dept-btn"
                label={id.common.save}
                busy={deptBusy()}
                onPress={() => void handleSaveDept()}
              />
            </>
          }
        >
          <If when={Boolean(deptModalError())}>
            <AlertBanner tone="danger" message={deptModalError() ?? ""} />
          </If>
          <AppInput
            testID="admin-dept-name-input"
            label={`Nama ${id.glossary.department}`}
            required
            value={deptName()}
            onChange={(v) => deptName.set(v)}
          />
          <AppInput
            testID="admin-dept-code-input"
            label="Kode Unit Kerja"
            required
            value={deptCode()}
            placeholder="Contoh: SEKRET"
            onChange={(v) => deptCode.set(v)}
          />
          <AppSelect
            label="Induk Unit Kerja (Opsional)"
            cleanable
            items={deptItems().filter((d) => d.value !== editingDept()?.id)}
            value={deptParentId()}
            onChange={(v) => deptParentId.set(v)}
          />
          <AppSwitch
            checked={deptActive()}
            label="Status Aktif"
            onChange={(v) => deptActive.set(v)}
          />
        </ModalDialog>

        {/* MODAL: LOCATION */}
        <ModalDialog
          open={locModalOpen()}
          title={editingLoc() ? `Ubah ${id.glossary.location}` : `Tambah ${id.glossary.location}`}
          onClose={() => locModalOpen.set(false)}
          footer={
            <>
              <AppButton
                label={id.common.cancel}
                variant="secondary"
                onPress={() => locModalOpen.set(false)}
              />
              <AppButton
                testID="admin-save-loc-btn"
                label={id.common.save}
                busy={locBusy()}
                onPress={() => void handleSaveLoc()}
              />
            </>
          }
        >
          <If when={Boolean(locModalError())}>
            <AlertBanner tone="danger" message={locModalError() ?? ""} />
          </If>
          <AppInput
            testID="admin-loc-name-input"
            label={`Nama ${id.glossary.location}`}
            required
            value={locName()}
            onChange={(v) => locName.set(v)}
          />
          <AppInput
            label="Alamat / Gedung"
            value={locAddress()}
            onChange={(v) => locAddress.set(v)}
          />
          <AppInput
            testID="admin-loc-pin-input"
            label={
              editingLoc()
                ? "Atur / Ganti PIN Kiosk Baru (Kosongkan jika tetap)"
                : "PIN Kiosk (4–12 Karakter)"
            }
            masked
            value={locPin()}
            onChange={(v) => locPin.set(v)}
          />
          <If when={Boolean(editingLoc()?.has_kiosk_pin)}>
            <AppSwitch
              checked={locClearPin()}
              label="Hapus / Nonaktifkan PIN Kiosk pada Lokasi ini"
              onChange={(v) => locClearPin.set(v)}
            />
          </If>
          <AppSwitch
            checked={locActive()}
            label="Status Aktif"
            onChange={(v) => locActive.set(v)}
          />
        </ModalDialog>

        {/* MODAL: MEETING ROOM */}
        <ModalDialog
          open={roomModalOpen()}
          title={editingRoom() ? `Ubah ${id.glossary.meetingRoom}` : `Tambah ${id.glossary.meetingRoom}`}
          onClose={() => roomModalOpen.set(false)}
          footer={
            <>
              <AppButton
                label={id.common.cancel}
                variant="secondary"
                onPress={() => roomModalOpen.set(false)}
              />
              <AppButton
                testID="admin-save-room-btn"
                label={id.common.save}
                busy={roomBusy()}
                onPress={() => void handleSaveRoom()}
              />
            </>
          }
        >
          <If when={Boolean(roomModalError())}>
            <AlertBanner tone="danger" message={roomModalError() ?? ""} />
          </If>
          <AppSelect
            label={id.glossary.location}
            required
            items={locItems()}
            value={roomLocationId()}
            onChange={(v) => roomLocationId.set(v)}
          />
          <View class="flex-row flex-wrap gap-3">
            <AppInput
              testID="admin-room-code-input"
              label="Kode Ruangan"
              required
              value={roomCode()}
              placeholder="Contoh: RR-APTIKA-01"
              onChange={(v) => roomCode.set(v)}
              class="flex-1 min-w-[140px]"
            />
            <AppInput
              testID="admin-room-name-input"
              label="Nama Ruang Rapat"
              required
              value={roomName()}
              placeholder="Contoh: Ruang Rapat Utama"
              onChange={(v) => roomName.set(v)}
              class="flex-1 min-w-[200px]"
            />
          </View>
          <View class="flex-row flex-wrap gap-3">
            <AppInput
              label="Lantai / Zona"
              value={roomFloor()}
              placeholder="Contoh: Lantai 2"
              onChange={(v) => roomFloor.set(v)}
              class="flex-1 min-w-[140px]"
            />
            <AppInput
              testID="admin-room-capacity-input"
              label="Kapasitas (Orang)"
              required
              keyboardType="numeric"
              value={roomCapacity()}
              onChange={(v) => roomCapacity.set(v)}
              class="w-[140px]"
            />
          </View>
          <AppInput
            label="Fasilitas (pisahkan dengan koma)"
            value={roomFacilities()}
            placeholder="Proyektor, Audio Konferensi, Wi-Fi"
            onChange={(v) => roomFacilities.set(v)}
          />
          <AppSwitch
            checked={roomVipOnly()}
            label="Khusus Protokol Tamu VIP (tidak tampil di formulir publik)"
            onChange={(v) => roomVipOnly.set(v)}
          />
          <AppSwitch
            checked={roomActive()}
            label="Status Aktif"
            onChange={(v) => roomActive.set(v)}
          />
        </ModalDialog>

        {/* MODAL: USER */}
        <ModalDialog
          open={userModalOpen()}
          title={editingUser() ? "Ubah Data Pegawai" : "Tambah Pegawai OPD"}
          onClose={() => userModalOpen.set(false)}
          footer={
            <>
              <AppButton
                label={id.common.cancel}
                variant="secondary"
                onPress={() => userModalOpen.set(false)}
              />
              <AppButton
                testID="admin-save-user-btn"
                label={id.common.save}
                busy={userBusy()}
                onPress={() => void handleSaveUser()}
              />
            </>
          }
        >
          <If when={Boolean(userModalError())}>
            <AlertBanner tone="danger" message={userModalError() ?? ""} />
          </If>
          <AppInput
            testID="admin-user-name-input"
            label="Nama Lengkap Pegawai"
            required
            value={userFullName()}
            onChange={(v) => userFullName.set(v)}
          />
          <AppInput
            testID="admin-user-email-input"
            label="Email Dinas"
            required
            keyboardType="email-address"
            value={userEmail()}
            onChange={(v) => userEmail.set(v)}
          />
          <View class="flex-row flex-wrap gap-3">
            <AppInput
              label="NIP"
              value={userNip()}
              onChange={(v) => userNip.set(v)}
              class="flex-1 min-w-[160px]"
            />
            <AppInput
              label="Jabatan"
              value={userTitle()}
              onChange={(v) => userTitle.set(v)}
              class="flex-1 min-w-[160px]"
            />
          </View>
          <AppSelect
            label="Peran Pengguna"
            required
            items={[
              { value: "approver_host", title: id.roles.approver_host! },
              { value: "receptionist", title: id.roles.receptionist! },
              { value: "agency_admin", title: id.roles.agency_admin! },
              { value: "executive", title: id.roles.executive! },
            ]}
            value={userRole()}
            onChange={(v) => userRole.set((v as UserRole) || "approver_host")}
          />
          <AppSelect
            label={`${id.glossary.department} (${id.common.optionalField})`}
            cleanable
            items={deptItems()}
            value={userDeptId()}
            onChange={(v) => userDeptId.set(v)}
          />
          <AppInput
            testID="admin-user-password-input"
            label={
              editingUser()
                ? "Kata Sandi Baru (Kosongkan jika tidak diubah)"
                : "Kata Sandi Awal"
            }
            required={!editingUser()}
            masked
            value={userPassword()}
            onChange={(v) => userPassword.set(v)}
          />
          <AppSwitch
            checked={userActive()}
            label="Akun Aktif"
            onChange={(v) => userActive.set(v)}
          />
        </ModalDialog>
      </If>
    </View>
  );
}
