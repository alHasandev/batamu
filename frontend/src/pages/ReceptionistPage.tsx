import { untracked, signal, Text, View, type JSX } from "nsh";
import type { SelectItem } from "nsh/base";

import {
  agencyAttachmentUrl,
  ApiError,
  checkInAgencyVisit,
  checkOutAgencyVisit,
  createAgencyWalkIn,
  getAgencyVisitDetail,
  listAgencyDepartments,
  listAgencyHosts,
  listAgencyLocations,
  listAgencyMeetingRooms,
  listAgencyVisits,
  openExternalUrl,
  openVisitBadge,
} from "../api/client";
import type {
  AgencyHostOption,
  AgencyVisitDetailResponse,
  AgencyVisitView,
  DepartmentView,
  LocationView,
  MeetingRoomView,
} from "../api/types";
import {
  AlertBanner,
  AppButton,
  RefreshButton,
  AppCheckbox,
  AppInput,
  AppSelect,
  AppSwitch,
  Badge,
  Card,
  EmptyState,
  ModalDialog,
  SectionHeader,
  SegmentTabs,
  VisitStatusBadge,
} from "../components/ui";
import { id } from "../i18n/id";
import { formatTimeRangeId, todayIsoDate } from "../platform/format";
import {
  formatFileSize,
  parseQrVisitInput,
  pickVisitorPhotoFile,
  type PickedUploadResult,
} from "../platform/scanner";
import { currentUser } from "../state/session";

export function ReceptionistPage(): JSX.Element {
  const user = () => currentUser();
  const hasAccess = () => {
    const r = user()?.role;
    return r === "receptionist" || r === "agency_admin";
  };

  const visits = signal<AgencyVisitView[]>([]);
  const departments = signal<DepartmentView[]>([]);
  const locations = signal<LocationView[]>([]);
  const meetingRooms = signal<MeetingRoomView[]>([]);
  const hosts = signal<AgencyHostOption[]>([]);
  const loading = signal(false);
  const error = signal<string | null>(null);
  const loadError = signal<string | null>(null);
  const feedback = signal<string | null>(null);

  const lastCheckIn = signal<string | null>(null);
  const printing = signal(false);

  const selectedBadges = signal<string[]>([]);
  const printableIds = () => visits().filter((v) => v.status === "checked_in").map((v) => v.id);

  async function printBadge(visitId: string | string[]): Promise<void> {
    if (printing()) return;
    printing.set(true);
    error.set(null);
    try {
      if (!(await openVisitBadge(visitId))) {
        error.set("Browser tidak dapat membuka kartu tamu.");
      }
    } catch (err) {
      error.set(err instanceof ApiError && err.status === 409
        ? "Kartu hanya bisa dicetak selama tamu masih check-in."
        : "Gagal membuka kartu tamu. Silakan coba lagi.");
    } finally {
      printing.set(false);
    }
  }

  // Filters & HID scanner box
  const scannerText = signal("");
  const dateFilter = signal(todayIsoDate());
  const statusTab = signal<string>("all");
  const locationFilter = signal<string | null>(null);
  const vipOnlyFilter = signal(false);
  let scannerInputRef: { focus: () => void; blur: () => void } | null = null;

  // Check-in Modal
  const checkInOpen = signal(false);
  const activeVisitDetail = signal<AgencyVisitDetailResponse | null>(null);
  const checkInActualCount = signal("1");
  const checkInBadgeNumber = signal("");
  const checkInLocationId = signal<string | null>(null);
  const checkInNote = signal("");
  const checkedMemberIds = signal<string[]>([]);
  const actionBusy = signal(false);
  const modalError = signal<string | null>(null);

  // Detail Modal
  const detailOpen = signal(false);

  // Quick Walk-in Modal
  const walkInOpen = signal(false);
  const walkInDeptId = signal<string | null>(null);
  const walkInLocId = signal<string | null>(null);
  const walkInHostId = signal<string | null>(null);
  const walkInPartyType = signal<"individual" | "group">("individual");
  const walkInName = signal("");
  const walkInOrigin = signal("");
  const walkInPhone = signal("");
  const walkInEmail = signal("");
  const walkInDocNumber = signal("");
  const walkInGuestCount = signal("1");
  const walkInBadge = signal("");
  const walkInPurpose = signal<string | null>("Koordinasi");
  const walkInDetail = signal("");
  const walkInConsent = signal(true);
  const walkInPhoto = signal<PickedUploadResult | null>(null);

  async function loadLookupsAndVisits(): Promise<void> {
    if (!hasAccess()) return;
    loading.set(true);
    loadError.set(null);
    try {
      const [depts, locs, rooms, hostList] = await Promise.all([
        listAgencyDepartments(true),
        listAgencyLocations(true),
        listAgencyMeetingRooms({ active_only: true }),
        listAgencyHosts(),
      ]);
      departments.set(depts);
      locations.set(locs);
      meetingRooms.set(rooms);
      hosts.set(hostList);
      if (!walkInDeptId() && depts[0]) walkInDeptId.set(depts[0].id);
      if (!walkInLocId() && locs[0]) walkInLocId.set(locs[0].id);
      await loadVisitsList();
    } catch (err) {
      loadError.set(err instanceof ApiError ? err.firstError() : "Gagal memuat data lobi.");
    } finally {
      loading.set(false);
    }
  }

  async function loadVisitsList(): Promise<void> {
    selectedBadges.set([]);
    loading.set(true);
    loadError.set(null);
    try {
      const list = await listAgencyVisits({
        date: dateFilter().trim() || undefined,
        status: statusTab() === "all" ? undefined : statusTab(),
        location_id: locationFilter(),
        is_vip: vipOnlyFilter() ? true : undefined,
        limit: 100,
      });
      visits.set(list);
    } catch (err) {
      loadError.set(
        err instanceof ApiError
          ? err.firstError()
          : "Gagal memuat daftar kunjungan.",
      );
    } finally {
      loading.set(false);
    }
  }

  untracked(() => {
    void loadLookupsAndVisits();
  });

  async function openCheckInModal(visitId: string): Promise<void> {
    modalError.set(null);
    try {
      const detail = await getAgencyVisitDetail(visitId);
      activeVisitDetail.set(detail);
      checkInActualCount.set(String(detail.data.planned_guest_count || 1));
      checkInBadgeNumber.set(detail.data.visitor_badge_number ?? "");
      checkInLocationId.set(
        detail.data.location_id ?? locations()[0]?.id ?? null,
      );
      checkInNote.set("");
      checkedMemberIds.set(detail.members.map((m) => m.id));
      checkInOpen.set(true);
    } catch (err) {
      error.set(
        err instanceof ApiError ? err.firstError() : "Gagal memuat detail kunjungan.",
      );
    }
  }

  async function openDetailModal(visitId: string): Promise<void> {
    modalError.set(null);
    try {
      const detail = await getAgencyVisitDetail(visitId);
      activeVisitDetail.set(detail);
      detailOpen.set(true);
    } catch (err) {
      error.set(
        err instanceof ApiError ? err.firstError() : "Gagal memuat detail kunjungan.",
      );
    }
  }

  async function handleScannerSubmit(rawInput?: string): Promise<void> {
    const raw = rawInput ?? scannerText();
    const parsed = parseQrVisitInput(raw);
    error.set(null);
    feedback.set(null);
    lastCheckIn.set(null);
    if (!parsed.visitCode) {
      error.set("Kode Kunjungan atau payload QR tidak dikenali.");
      return;
    }
    try {
      const found = await listAgencyVisits({ search: parsed.visitCode, limit: 10 });
      const exact =
        found.find((v) => v.visit_code.toUpperCase() === parsed.visitCode) ??
        found[0];
      if (!exact) {
        error.set(`Kunjungan dengan kode ${parsed.visitCode} tidak ditemukan pada OPD ini.`);
        return;
      }
      scannerText.set("");
      if (exact.status === "approved") {
        await openCheckInModal(exact.id);
      } else {
        await openDetailModal(exact.id);
      }
    } catch (err) {
      error.set(
        err instanceof ApiError ? err.firstError() : "Gagal memverifikasi kode QR.",
      );
    }
  }

  async function handleConfirmCheckIn(): Promise<void> {
    const detail = activeVisitDetail();
    if (!detail) return;
    modalError.set(null);
    const parsedCount = Number.parseInt(checkInActualCount(), 10);
    actionBusy.set(true);
    try {
      const updated = await checkInAgencyVisit(detail.data.id, {
        actual_guest_count:
          Number.isFinite(parsedCount) && parsedCount > 0 ? parsedCount : null,
        visitor_badge_number: checkInBadgeNumber().trim() || null,
        location_id: checkInLocationId(),
        checked_in_member_ids: checkedMemberIds(),
        note: checkInNote().trim() || null,
      });
      checkInOpen.set(false);
      lastCheckIn.set(updated.data.id);
      feedback.set(
        `Check-in ${updated.data.visit_code} (${updated.data.visitor_name}) berhasil dicatat.`,
      );
      await loadVisitsList();
      scannerInputRef?.focus();
    } catch (err) {
      modalError.set(
        err instanceof ApiError ? err.firstError() : "Gagal mencatat check-in.",
      );
    } finally {
      actionBusy.set(false);
    }
  }

  async function handleOneClickCheckOut(visit: AgencyVisitView): Promise<void> {
    error.set(null);
    feedback.set(null);
    lastCheckIn.set(null);
    try {
      await checkOutAgencyVisit(visit.id, "Check-out meja resepsionis");
      feedback.set(`Check-out ${visit.visit_code} (${visit.visitor_name}) selesai.`);
      await loadVisitsList();
      scannerInputRef?.focus();
    } catch (err) {
      error.set(
        err instanceof ApiError ? err.firstError() : "Gagal mencatat check-out.",
      );
    }
  }

  async function handleSubmitWalkIn(): Promise<void> {
    modalError.set(null);
    if (!walkInDeptId()) {
      modalError.set("Pilih Unit Kerja tujuan terlebih dahulu.");
      return;
    }
    if (!walkInName().trim()) {
      modalError.set("Nama Tamu wajib diisi.");
      return;
    }
    const count = Number.parseInt(walkInGuestCount(), 10);
    actionBusy.set(true);
    try {
      const res = await createAgencyWalkIn({
        department_id: walkInDeptId()!,
        location_id: walkInLocId(),
        host_user_id: walkInHostId(),
        party_type: walkInPartyType(),
        visitor_name: walkInName().trim(),
        visitor_origin: walkInOrigin().trim() || null,
        visitor_phone: walkInPhone().trim() || null,
        visitor_email: walkInEmail().trim() || null,
        id_doc_type: walkInDocNumber().trim() ? "ktp" : null,
        id_doc_number: walkInDocNumber().trim() || null,
        planned_guest_count: Number.isFinite(count) && count > 0 ? count : 1,
        actual_guest_count: Number.isFinite(count) && count > 0 ? count : 1,
        purpose_category: walkInPurpose() || "Koordinasi",
        purpose_detail: walkInDetail().trim() || null,
        visitor_badge_number: walkInBadge().trim() || null,
        privacy_consent_accepted: walkInConsent(),
        photoFile: walkInPhoto()?.file ?? null,
      });
      walkInOpen.set(false);
      walkInName.set("");
      walkInOrigin.set("");
      walkInPhone.set("");
      walkInEmail.set("");
      walkInDocNumber.set("");
      walkInBadge.set("");
      walkInDetail.set("");
      walkInPhoto.set(null);
      lastCheckIn.set(res.data.id);
      feedback.set(
        `Tamu Langsung ${res.data.visit_code} (${res.data.visitor_name}) tercatat check-in.`,
      );
      await loadVisitsList();
    } catch (err) {
      modalError.set(
        err instanceof ApiError ? err.firstError() : "Gagal mencatat Tamu Langsung.",
      );
    } finally {
      actionBusy.set(false);
    }
  }

  const deptMap = () => {
    const map: Record<string, string> = {};
    for (const d of departments()) map[d.id] = `${d.code} — ${d.name}`;
    return map;
  };
  const roomMap = () => {
    const map: Record<string, MeetingRoomView> = {};
    for (const r of meetingRooms()) map[r.id] = r;
    return map;
  };
  const hostMap = () => {
    const map: Record<string, AgencyHostOption> = {};
    for (const h of hosts()) map[h.id] = h;
    return map;
  };
  const locItems = (): SelectItem[] =>
    locations().map((l) => ({ value: l.id, title: l.name }));
  const deptItems = (): SelectItem[] =>
    departments().map((d) => ({ value: d.id, title: `${d.code} — ${d.name}` }));
  const hostItems = (): SelectItem[] =>
    hosts().map((h) => ({
      value: h.id,
      title: h.job_title ? `${h.full_name} (${h.job_title})` : h.full_name,
    }));

  return (
    <View class="gap-5">
      <If
        when={hasAccess()}
        else={
          <AlertBanner
            tone="danger"
            title="Akses Ditolak"
            message="Halaman Meja Resepsionis hanya dapat diakses oleh Resepsionis / Satpam atau Admin OPD."
          />
        }
      >
        {/* HID Scanner Focus Bar */}
        <Card class="border-[#0f2d52] bg-sky-50/40">
          <SectionHeader
            title={id.receptionist.title}
            subtitle={id.receptionist.scannerHint}
            right={
              <AppButton
                testID="recep-open-walkin-btn"
                label={id.receptionist.quickWalkInButton}
                variant="success"
                onPress={() => {
                  modalError.set(null);
                  walkInOpen.set(true);
                }}
              />
            }
          />
          <View class="flex-row flex-wrap items-end gap-3">
            <AppInput
              inputRef={(ref) => {
                scannerInputRef = ref;
              }}
              testID="recep-scanner-input"
              label={id.receptionist.scannerTitle}
              autoFocus
              value={scannerText()}
              placeholder={id.receptionist.scannerPlaceholder}
              submitBehavior="submit"
              onChange={(val) => scannerText.set(val)}
              onSubmit={(text) => void handleScannerSubmit(text)}
              class="flex-1 min-w-[260px]"
            />
            <AppButton
              testID="recep-scanner-submit"
              label={id.receptionist.scanVerifyButton}
              onPress={() => void handleScannerSubmit()}
            />
          </View>
        </Card>

        <If when={Boolean(error())}>
          <AlertBanner tone="danger" message={error() ?? ""} />
        </If>
        <If when={Boolean(feedback())}>
          <AlertBanner tone="success" message={feedback() ?? ""} />
          <If when={Boolean(lastCheckIn())}>
            <AppButton
              testID="recep-print-latest"
              label={id.receptionist.printBadge}
              disabled={printing()}
              onPress={() => void printBadge(lastCheckIn()!)}
            />
          </If>
        </If>

        {/* Daily Filters & Status Tabs */}
        <Card>
          <View class="flex-row flex-wrap items-end justify-between gap-3">
            <SegmentTabs
              tabs={[
                { key: "all", label: "Semua", testID: "recep-tab-all" },
                {
                  key: "approved",
                  label: "Siap Check-in",
                  testID: "recep-tab-approved",
                },
                {
                  key: "checked_in",
                  label: "Sedang Berkunjung",
                  testID: "recep-tab-checked-in",
                },
                {
                  key: "checked_out",
                  label: "Selesai",
                  testID: "recep-tab-checked-out",
                },
                {
                  key: "auto_closed_unreported",
                  label: "Ditutup Otomatis",
                },
              ]}
              activeKey={statusTab()}
              onSelect={(k) => {
                statusTab.set(k);
                void loadVisitsList();
              }}
            />

            <View class="w-full flex-row flex-wrap items-end gap-2">
              <AppInput
                testID="recep-date-filter"
                label="Tanggal"
                value={dateFilter()}
                placeholder="YYYY-MM-DD"
                onChange={(v) => dateFilter.set(v)}
                class="w-[140px]"
              />
              <AppSelect
                label={id.glossary.location}
                cleanable
                items={locItems()}
                value={locationFilter()}
                placeholder="Semua Lokasi"
                onChange={(v) => {
                  locationFilter.set(v);
                  void loadVisitsList();
                }}
                class="flex-1 min-w-[160px]"
              />
              <AppSwitch
                checked={vipOnlyFilter()}
                label="Khusus Tamu VIP"
                onChange={(v) => {
                  vipOnlyFilter.set(v);
                  void loadVisitsList();
                }}
              />
              <RefreshButton
                busy={loading()}
                onPress={() => void loadVisitsList()}
              />
              <If when={Boolean(dateFilter())}>
                <AppButton
                  label="Semua Tanggal"
                  variant="ghost"
                  size="sm"
                  onPress={() => {
                    dateFilter.set("");
                    void loadVisitsList();
                  }}
                />
              </If>
            </View>
          </View>

          <If when={loading()}>
            <Text class="text-sm text-slate-500">{id.common.loading}</Text>
          </If>
          <If when={!loading() && Boolean(loadError())}>
            <AlertBanner tone="danger" message={loadError() ?? ""} />
          </If>

          <If when={!loading() && !loadError() && visits().length === 0}>
            <EmptyState
              title="Belum ada kunjungan untuk filter saat ini."
              description="Gunakan kotak pemindai QR di atas atau pilih 'Semua Tanggal' untuk melihat jadwal lainnya."
            />
          </If>

          <If when={!loading() && !loadError() && printableIds().length > 0}>
            <View class="rounded-xl border border-teal-200 bg-teal-50 p-4 gap-2">
              <View class="flex-row flex-wrap items-center justify-between gap-3">
                <AppCheckbox
                  label={printableIds().length > 50 ? "Pilih 50 pertama" : "Pilih semua yang sudah check-in"}
                  checked={printableIds().slice(0, 50).every((key) => selectedBadges().includes(key))}
                  onChange={(checked) => selectedBadges.set(checked ? printableIds().slice(0, 50) : [])}
                />
                <AppButton
                  testID="recep-print-batch"
                  label={`Cetak Massal (${selectedBadges().length})`}
                  disabled={printing() || !selectedBadges().length}
                  onPress={() => void printBadge(selectedBadges())}
                />
              </View>
              <Text class="text-xs text-slate-600">
                A4 · Jumlah kartu per halaman menyesuaikan ukuran · Garis potong · Maksimal 50 kartu. Satu kartu per kunjungan.
              </Text>
            </View>
          </If>

          <View class="gap-3">
            <Each of={!loading() && !loadError() ? visits() : []}>
              {(visit) => (
                <View class="rounded-xl border border-slate-300 bg-slate-50/70 p-4 gap-3">
                  <View class="flex-row flex-wrap items-start justify-between gap-3">
                    <View class="gap-1 flex-1 min-w-[230px]">
                      <View class="flex-row flex-wrap items-center gap-2">
                        <Text class="text-sm font-bold text-[#0f2d52]">
                          {visit().visit_code}
                        </Text>
                        <VisitStatusBadge status={visit().status} />
                        <If when={visit().is_vip}>
                          <Badge
                            label={id.vipTiers[visit().vip_tier ?? "vip_pimpinan"] ?? "VIP"}
                            tone="warning"
                          />
                        </If>
                        <Badge
                          label={
                            id.visitKinds[visit().visit_kind] ??
                            visit().visit_kind
                          }
                          tone="neutral"
                        />
                        <If when={Boolean(visit().visitor_badge_number)}>
                          <Badge
                            label={`${id.glossary.visitorBadge}: ${visit().visitor_badge_number}`}
                            tone="accent"
                          />
                        </If>
                      </View>
                      <Text class="text-base font-bold text-slate-900">
                        {visit().visitor_name}
                        {visit().visitor_origin
                          ? ` (${visit().visitor_origin})`
                          : ""}
                      </Text>
                      <Text class="text-xs text-slate-600">
                        {deptMap()[visit().department_id] ?? "Unit Kerja"} · Tamu:{" "}
                        {visit().actual_guest_count ??
                          visit().planned_guest_count}{" "}
                        orang · {visit().purpose_category}
                      </Text>
                      <Text class="text-xs text-slate-500">
                        Jadwal:{" "}
                        {formatTimeRangeId(
                          visit().scheduled_start_at,
                          visit().scheduled_end_at,
                        )}
                        {visit().meeting_room_id
                          ? ` · Ruang: ${roomMap()[visit().meeting_room_id!]?.name ?? "Ruang Rapat"}`
                          : ""}
                      </Text>
                      <If when={visit().is_vip}>
                        <Text class="text-xs font-semibold text-amber-800">
                          Protokol VIP
                          {visit().protocol_officer_user_id
                            ? ` · Petugas: ${hostMap()[visit().protocol_officer_user_id!]?.full_name ?? "-"}`
                            : ""}
                          {visit().parking_slot ? ` · Parkir: ${visit().parking_slot}` : ""}
                          {visit().protocol_notes ? ` · ${visit().protocol_notes}` : ""}
                        </Text>
                      </If>
                    </View>

                    <View class="flex-row flex-wrap items-center gap-2">
                      <If when={visit().status === "approved"}>
                        <AppButton
                          testID={`recep-checkin-${visit().visit_code}`}
                          label={id.receptionist.checkInAction}
                          variant="success"
                          size="sm"
                          onPress={() => void openCheckInModal(visit().id)}
                        />
                      </If>
                      <If when={visit().status === "checked_in"}>
                        <AppCheckbox
                          label="Pilih untuk cetak"
                          checked={selectedBadges().includes(visit().id)}
                          onChange={(checked) => {
                            const ids = selectedBadges();
                            if (checked && ids.length >= 50) {
                              error.set("Maksimal 50 kartu per cetakan.");
                              return;
                            }
                            selectedBadges.set(checked ? [...ids, visit().id] : ids.filter((key) => key !== visit().id));
                          }}
                        />
                        <AppButton
                          testID={`recep-print-${visit().visit_code}`}
                          label={id.receptionist.printBadge}
                          variant="secondary"
                          size="sm"
                          disabled={printing()}
                          onPress={() => void printBadge(visit().id)}
                        />
                        <AppButton
                          testID={`recep-checkout-${visit().visit_code}`}
                          label={id.receptionist.checkOutAction}
                          variant="primary"
                          size="sm"
                          onPress={() => void handleOneClickCheckOut(visit())}
                        />
                      </If>
                      <AppButton
                        label={id.receptionist.viewDetailAction}
                        variant="secondary"
                        size="sm"
                        onPress={() => void openDetailModal(visit().id)}
                      />
                    </View>
                  </View>
                </View>
              )}
            </Each>
          </View>
        </Card>

        {/* Check-in Modal */}
        <ModalDialog
          open={checkInOpen()}
          title={id.receptionist.checkInDialogTitle}
          subtitle={
            activeVisitDetail()
              ? `${activeVisitDetail()?.data.visit_code} — ${activeVisitDetail()?.data.visitor_name}`
              : undefined
          }
          onClose={() => checkInOpen.set(false)}
          footer={
            <>
              <AppButton
                label={id.common.cancel}
                variant="secondary"
                onPress={() => checkInOpen.set(false)}
              />
              <AppButton
                testID="recep-confirm-checkin-btn"
                label="Konfirmasi Check-in"
                variant="success"
                busy={actionBusy()}
                onPress={() => void handleConfirmCheckIn()}
              />
            </>
          }
        >
          <If when={Boolean(modalError())}>
            <AlertBanner tone="danger" message={modalError() ?? ""} />
          </If>
          <View class="flex-row flex-wrap gap-3">
            <AppInput
              testID="recep-actual-count"
              label={id.receptionist.actualGuestCountLabel}
              required
              keyboardType="numeric"
              value={checkInActualCount()}
              onChange={(v) => checkInActualCount.set(v)}
              class="flex-1 min-w-[160px]"
            />
            <AppInput
              testID="recep-badge-number"
              label={id.receptionist.badgeNumberLabel}
              value={checkInBadgeNumber()}
              placeholder="Contoh: KT-014"
              onChange={(v) => checkInBadgeNumber.set(v)}
              class="flex-1 min-w-[180px]"
            />
          </View>
          <AppSelect
            label={`${id.glossary.location} Check-in`}
            items={locItems()}
            value={checkInLocationId()}
            onChange={(v) => checkInLocationId.set(v)}
          />
          <If when={(activeVisitDetail()?.members.length ?? 0) > 0}>
            <View class="gap-2">
              <Text class="text-xs font-bold text-slate-700">
                Verifikasi Kehadiran Anggota Rombongan:
              </Text>
              <Each of={activeVisitDetail()?.members ?? []}>
                {(member) => (
                  <AppCheckbox
                    checked={checkedMemberIds().includes(member().id)}
                    label={
                      member().title_or_role
                        ? `${member().full_name} (${member().title_or_role})`
                        : member().full_name
                    }
                    onChange={(isChecked) => {
                      const prev = checkedMemberIds();
                      checkedMemberIds.set(
                        isChecked
                          ? Array.from(new Set([...prev, member().id]))
                          : prev.filter((idVal) => idVal !== member().id),
                      );
                    }}
                  />
                )}
              </Each>
            </View>
          </If>
          <AppInput
            label="Catatan Lobi (Opsional)"
            value={checkInNote()}
            onChange={(v) => checkInNote.set(v)}
          />
        </ModalDialog>

        {/* Detail Modal */}
        <ModalDialog
          open={detailOpen()}
          title={activeVisitDetail()?.data.visit_code ?? "Detail Kunjungan"}
          subtitle={activeVisitDetail()?.data.visitor_name}
          onClose={() => detailOpen.set(false)}
          footer={
            <AppButton
              label={id.common.close}
              variant="secondary"
              onPress={() => detailOpen.set(false)}
            />
          }
        >
          <If when={Boolean(activeVisitDetail())}>
            <View class="gap-2">
              <VisitStatusBadge
                status={activeVisitDetail()?.data.status ?? "submitted"}
              />
              <Text class="text-xs text-slate-700">
                Keperluan: {activeVisitDetail()?.data.purpose_category}
                {activeVisitDetail()?.data.purpose_detail
                  ? ` — ${activeVisitDetail()?.data.purpose_detail}`
                  : ""}
              </Text>
              <Text class="text-xs text-slate-700">
                Telepon (Tersamarkan):{" "}
                {activeVisitDetail()?.data.visitor_phone_masked ?? "-"} · ID:{" "}
                {activeVisitDetail()?.data.id_doc_number_masked ?? "-"}
              </Text>
              <View class="flex-row flex-wrap gap-2 pt-2">
                <If when={Boolean(activeVisitDetail()?.data.has_letter)}>
                  <AppButton
                    label={id.approver.previewLetterBtn}
                    variant="secondary"
                    size="sm"
                    onPress={() =>
                      void openExternalUrl(
                        agencyAttachmentUrl(
                          activeVisitDetail()?.data.id ?? "",
                          "letter",
                        ),
                      )
                    }
                  />
                </If>
                <If when={Boolean(activeVisitDetail()?.data.has_photo)}>
                  <AppButton
                    label={id.approver.previewPhotoBtn}
                    variant="secondary"
                    size="sm"
                    onPress={() =>
                      void openExternalUrl(
                        agencyAttachmentUrl(
                          activeVisitDetail()?.data.id ?? "",
                          "photo",
                        ),
                      )
                    }
                  />
                </If>
              </View>
            </View>
          </If>
        </ModalDialog>

        {/* Quick Walk-In Modal */}
        <ModalDialog
          open={walkInOpen()}
          title={id.receptionist.walkInDialogTitle}
          onClose={() => walkInOpen.set(false)}
          footer={
            <>
              <AppButton
                label={id.common.cancel}
                variant="secondary"
                onPress={() => walkInOpen.set(false)}
              />
              <AppButton
                testID="recep-walkin-submit"
                label="Simpan & Check-in Walk-in"
                variant="success"
                busy={actionBusy()}
                onPress={() => void handleSubmitWalkIn()}
              />
            </>
          }
        >
          <If when={Boolean(modalError())}>
            <AlertBanner tone="danger" message={modalError() ?? ""} />
          </If>
          <View class="flex-row flex-wrap gap-3">
            <AppSelect
              label={id.glossary.department}
              required
              items={deptItems()}
              value={walkInDeptId()}
              onChange={(v) => walkInDeptId.set(v)}
              class="flex-1 min-w-[200px]"
            />
            <AppSelect
              label={id.glossary.location}
              cleanable
              items={locItems()}
              value={walkInLocId()}
              onChange={(v) => walkInLocId.set(v)}
              class="flex-1 min-w-[180px]"
            />
          </View>
          <AppSelect
            label={`${id.glossary.host} (${id.common.optionalField})`}
            searchable
            cleanable
            items={hostItems()}
            value={walkInHostId()}
            onChange={(v) => walkInHostId.set(v)}
          />
          <View class="flex-row gap-2">
            <AppButton
              label="Individu"
              size="sm"
              variant={walkInPartyType() === "individual" ? "primary" : "secondary"}
              onPress={() => walkInPartyType.set("individual")}
            />
            <AppButton
              label="Rombongan"
              size="sm"
              variant={walkInPartyType() === "group" ? "primary" : "secondary"}
              onPress={() => walkInPartyType.set("group")}
            />
          </View>
          <View class="flex-row flex-wrap gap-3">
            <AppInput
              testID="recep-walkin-name"
              label="Nama Lengkap Tamu"
              required
              value={walkInName()}
              onChange={(v) => walkInName.set(v)}
              class="flex-1 min-w-[200px]"
            />
            <AppInput
              testID="recep-walkin-origin"
              label="Instansi / Asal"
              value={walkInOrigin()}
              onChange={(v) => walkInOrigin.set(v)}
              class="flex-1 min-w-[200px]"
            />
          </View>
          <View class="flex-row flex-wrap gap-3">
            <AppInput
              label="Nomor Telepon"
              value={walkInPhone()}
              onChange={(v) => walkInPhone.set(v)}
              class="flex-1 min-w-[160px]"
            />
            <AppInput
              label="Nomor Identitas"
              value={walkInDocNumber()}
              onChange={(v) => walkInDocNumber.set(v)}
              class="flex-1 min-w-[160px]"
            />
          </View>
          <View class="flex-row flex-wrap gap-3">
            <AppInput
              label="Jumlah Tamu Hadir"
              keyboardType="numeric"
              value={walkInGuestCount()}
              onChange={(v) => walkInGuestCount.set(v)}
              class="w-[150px]"
            />
            <AppInput
              testID="recep-walkin-badge"
              label={id.receptionist.badgeNumberLabel}
              value={walkInBadge()}
              placeholder="KT-001"
              onChange={(v) => walkInBadge.set(v)}
              class="flex-1 min-w-[160px]"
            />
          </View>
          <AppSelect
            label="Kategori Keperluan"
            items={id.purposeCategories.map((c) => ({ value: c, title: c }))}
            value={walkInPurpose()}
            onChange={(v) => walkInPurpose.set(v)}
          />
          <AppInput
            label="Rincian Keperluan"
            value={walkInDetail()}
            onChange={(v) => walkInDetail.set(v)}
          />
          <View class="flex-row items-center gap-3">
            <AppButton
              label="Unggah Foto Tamu (Opsional)"
              variant="secondary"
              size="sm"
              onPress={async () => {
                try {
                  const p = await pickVisitorPhotoFile();
                  if (p) walkInPhoto.set(p);
                } catch (err) {
                  modalError.set(
                    err instanceof Error ? err.message : "Gagal memilih foto.",
                  );
                }
              }}
            />
            <If when={Boolean(walkInPhoto())}>
              <Text class="text-xs text-emerald-700">
                {walkInPhoto()?.name} ({formatFileSize(walkInPhoto()?.size ?? 0)})
              </Text>
            </If>
          </View>
          <AppCheckbox
            checked={walkInConsent()}
            label={id.visitForm.consentText}
            onChange={(checked) => walkInConsent.set(checked)}
          />
        </ModalDialog>
      </If>
    </View>
  );
}
