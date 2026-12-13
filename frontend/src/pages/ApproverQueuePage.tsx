import { untracked, signal, Text, View, type JSX } from "nsh";
import type { SelectItem } from "nsh/base";

import {
  agencyAttachmentUrl,
  ApiError,
  approveAgencyVisit,
  delegateAgencyVisit,
  getAgencySettings,
  getAgencyVisitDetail,
  listAgencyDepartments,
  listAgencyHosts,
  listAgencyLocations,
  listAgencyMeetingRooms,
  listAgencyVisits,
  openExternalUrl,
  rejectAgencyVisit,
  rescheduleAgencyVisit,
  updateAgencyVisitProtocol,
} from "../api/client";
import type {
  AgencyHostOption,
  AgencyVisitDetailResponse,
  AgencyVisitView,
  DepartmentView,
  LocationView,
  MeetingRoomView,
  ScheduleWarning,
  VipTier,
} from "../api/types";
import { refreshUnreadBadge } from "../components/AppShell";
import {
  AlertBanner,
  AppButton,
  RefreshButton,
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
import {
  buildRfc3339,
  formatDateTimeId,
  formatTimeRangeId,
  splitIsoToDateAndTime,
} from "../platform/format";
import { currentUser } from "../state/session";

export function ApproverQueuePage(): JSX.Element {
  const user = () => currentUser();
  const hasAccess = () => {
    const r = user()?.role;
    return r === "approver_host" || r === "agency_admin";
  };

  const statusFilter = signal<string>("submitted");
  const searchFilter = signal("");
  const queue = signal<AgencyVisitView[]>([]);
  const selectedDetail = signal<AgencyVisitDetailResponse | null>(null);
  const departments = signal<DepartmentView[]>([]);
  const locations = signal<LocationView[]>([]);
  const meetingRooms = signal<MeetingRoomView[]>([]);
  const hosts = signal<AgencyHostOption[]>([]);
  const timezone = signal<string>("Asia/Jakarta");

  const loading = signal(false);
  const detailLoading = signal(false);
  const error = signal<string | null>(null);
  const loadError = signal<string | null>(null);
  const feedback = signal<string | null>(null);
  const scheduleWarnings = signal<ScheduleWarning[]>([]);

  // Approve modal
  const approveOpen = signal(false);
  const approveLocationId = signal<string | null>(null);
  const approveRoomId = signal<string | null>(null);
  const approveForceRoomConflict = signal(false);
  const approveIsVip = signal(false);
  const approveVipTier = signal<string | null>("vip_pimpinan");
  const approveProtocolOfficerId = signal<string | null>(null);
  const approveParkingSlot = signal("");
  const approveProtocolNotes = signal("");
  const approveNote = signal("");

  // Protocol / Room modal
  const protocolOpen = signal(false);
  const protoIsVip = signal(false);
  const protoVipTier = signal<string | null>("vip_pimpinan");
  const protoOfficerId = signal<string | null>(null);
  const protoRoomId = signal<string | null>(null);
  const protoForceConflict = signal(false);
  const protoParkingSlot = signal("");
  const protoNotes = signal("");

  // Reject modal
  const rejectOpen = signal(false);
  const rejectReason = signal("");

  // Reschedule modal
  const rescheduleOpen = signal(false);
  const reschedDate = signal("");
  const reschedStart = signal("09:00");
  const reschedEnd = signal("10:00");
  const reschedReason = signal("");

  // Delegate modal
  const delegateOpen = signal(false);
  const delegateDeptId = signal<string | null>(null);
  const delegateHostId = signal<string | null>(null);
  const delegateNote = signal("");

  const actionBusy = signal(false);
  const modalError = signal<string | null>(null);

  async function initPage(): Promise<void> {
    if (!hasAccess()) return;
    loading.set(true);
    loadError.set(null);
    try {
      const [depts, locs, rooms, hostList, settings] = await Promise.all([
        listAgencyDepartments(true),
        listAgencyLocations(true),
        listAgencyMeetingRooms({ active_only: true }),
        listAgencyHosts(),
        getAgencySettings(),
      ]);
      departments.set(depts);
      locations.set(locs);
      meetingRooms.set(rooms);
      hosts.set(hostList);
      timezone.set(settings.operating_hours_json?.timezone || "Asia/Jakarta");
      await loadQueue();
      void refreshUnreadBadge();
    } catch (err) {
      loadError.set(
        err instanceof ApiError ? err.firstError() : "Gagal memuat antrean OPD.",
      );
    } finally {
      loading.set(false);
    }
  }

  async function loadQueue(): Promise<void> {
    loading.set(true);
    loadError.set(null);
    try {
      const list = await listAgencyVisits({
        status: statusFilter() === "all" ? undefined : statusFilter(),
        search: searchFilter().trim() || undefined,
        limit: 100,
      });
      queue.set(list);
      const curId = selectedDetail()?.data.id;
      const target = (curId && list.find((v) => v.id === curId)) ?? list[0];
      if (target) {
        await selectVisit(target.id);
      } else {
        selectedDetail.set(null);
      }
    } catch (err) {
      loadError.set(
        err instanceof ApiError ? err.firstError() : "Gagal memuat antrean.",
      );
    } finally {
      loading.set(false);
    }
  }

  async function selectVisit(visitId: string): Promise<void> {
    detailLoading.set(true);
    try {
      const res = await getAgencyVisitDetail(visitId);
      selectedDetail.set(res);
    } catch (err) {
      error.set(
        err instanceof ApiError ? err.firstError() : "Gagal memuat detail kunjungan.",
      );
    } finally {
      detailLoading.set(false);
    }
  }

  untracked(() => {
    void initPage();
  });

  const canDecide = () => {
    const st = selectedDetail()?.data.status;
    return st === "submitted" || st === "rescheduled" || st === "approved";
  };

  async function handleApprove(): Promise<void> {
    const cur = selectedDetail();
    if (!cur) return;
    modalError.set(null);
    actionBusy.set(true);
    try {
      const res = await approveAgencyVisit(cur.data.id, {
        location_id: approveLocationId(),
        meeting_room_id: approveRoomId(),
        force_room_conflict: approveForceRoomConflict(),
        is_vip: approveIsVip(),
        vip_tier: approveIsVip() ? ((approveVipTier() as VipTier) || "vip_pimpinan") : null,
        protocol_officer_user_id: approveIsVip() ? approveProtocolOfficerId() : null,
        parking_slot: approveIsVip() ? approveParkingSlot().trim() || null : null,
        protocol_notes: approveIsVip() ? approveProtocolNotes().trim() || null : null,
        note: approveNote().trim() || null,
      });
      selectedDetail.set(res);
      approveOpen.set(false);
      feedback.set(
        `Permohonan ${res.data.visit_code} disetujui. Tiket QR siap digunakan Tamu.`,
      );
      await loadQueue();
    } catch (err) {
      modalError.set(
        err instanceof ApiError ? err.firstError() : "Gagal menyetujui kunjungan.",
      );
    } finally {
      actionBusy.set(false);
    }
  }

  async function handleSaveProtocol(): Promise<void> {
    const cur = selectedDetail();
    if (!cur) return;
    modalError.set(null);
    actionBusy.set(true);
    try {
      const res = await updateAgencyVisitProtocol(cur.data.id, {
        is_vip: protoIsVip(),
        vip_tier: protoIsVip() ? ((protoVipTier() as VipTier) || "vip_pimpinan") : null,
        protocol_officer_user_id: protoIsVip() ? protoOfficerId() : null,
        meeting_room_id: protoRoomId(),
        force_room_conflict: protoForceConflict(),
        parking_slot: protoIsVip() ? protoParkingSlot().trim() || null : null,
        protocol_notes: protoIsVip() ? protoNotes().trim() || null : null,
        notify_priority: protoIsVip(),
      });
      selectedDetail.set(res);
      protocolOpen.set(false);
      feedback.set(
        `Protokol VIP & Ruang Rapat untuk ${res.data.visit_code} berhasil diperbarui.`,
      );
      await loadQueue();
    } catch (err) {
      modalError.set(
        err instanceof ApiError ? err.firstError() : "Gagal memperbarui protokol VIP.",
      );
    } finally {
      actionBusy.set(false);
    }
  }

  async function handleReject(): Promise<void> {
    const cur = selectedDetail();
    if (!cur) return;
    modalError.set(null);
    if (!rejectReason().trim()) {
      modalError.set("Alasan penolakan wajib diisi.");
      return;
    }
    actionBusy.set(true);
    try {
      const res = await rejectAgencyVisit(cur.data.id, rejectReason().trim());
      selectedDetail.set(res);
      rejectOpen.set(false);
      rejectReason.set("");
      feedback.set(`Permohonan ${res.data.visit_code} telah ditolak.`);
      await loadQueue();
    } catch (err) {
      modalError.set(
        err instanceof ApiError ? err.firstError() : "Gagal menolak kunjungan.",
      );
    } finally {
      actionBusy.set(false);
    }
  }

  async function handleReschedule(): Promise<void> {
    const cur = selectedDetail();
    if (!cur) return;
    modalError.set(null);
    scheduleWarnings.set([]);
    const startIso = buildRfc3339(reschedDate(), reschedStart(), timezone());
    const endIso = buildRfc3339(reschedDate(), reschedEnd(), timezone());
    if (!startIso || !endIso) {
      modalError.set("Format tanggal (YYYY-MM-DD) dan jam (HH:MM) harus valid.");
      return;
    }
    actionBusy.set(true);
    try {
      const res = await rescheduleAgencyVisit(cur.data.id, {
        scheduled_start_at: startIso,
        scheduled_end_at: endIso,
        reason: reschedReason().trim() || null,
      });
      selectedDetail.set(res);
      scheduleWarnings.set(res.warnings);
      rescheduleOpen.set(false);
      feedback.set(
        `Usulan jadwal baru untuk ${res.data.visit_code} dikirim ke Tamu untuk konfirmasi.`,
      );
      await loadQueue();
    } catch (err) {
      modalError.set(
        err instanceof ApiError ? err.firstError() : "Gagal menjadwalkan ulang.",
      );
    } finally {
      actionBusy.set(false);
    }
  }

  async function handleDelegate(): Promise<void> {
    const cur = selectedDetail();
    if (!cur) return;
    modalError.set(null);
    if (!delegateDeptId()) {
      modalError.set("Unit Kerja tujuan pelimpahan wajib dipilih.");
      return;
    }
    actionBusy.set(true);
    try {
      const res = await delegateAgencyVisit(cur.data.id, {
        department_id: delegateDeptId()!,
        host_user_id: delegateHostId(),
        note: delegateNote().trim() || null,
      });
      selectedDetail.set(res);
      delegateOpen.set(false);
      feedback.set(`Kunjungan ${res.data.visit_code} berhasil dialihkan.`);
      await loadQueue();
    } catch (err) {
      modalError.set(
        err instanceof ApiError ? err.firstError() : "Gagal mengalihkan kunjungan.",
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
  const deptItems = (): SelectItem[] =>
    departments().map((d) => ({ value: d.id, title: `${d.code} — ${d.name}` }));
  const locItems = (): SelectItem[] =>
    locations().map((l) => ({ value: l.id, title: l.name }));
  const roomMap = () => {
    const map: Record<string, MeetingRoomView> = {};
    for (const r of meetingRooms()) map[r.id] = r;
    return map;
  };
  const roomItems = (): SelectItem[] =>
    meetingRooms().map((r) => ({
      value: r.id,
      title: `${r.code} — ${r.name}${r.is_vip_only ? " [VIP]" : ""} (kap. ${r.capacity})`,
    }));
  const allHostItems = (): SelectItem[] =>
    hosts().map((h) => ({
      value: h.id,
      title: h.job_title ? `${h.full_name} (${h.job_title})` : h.full_name,
    }));
  const vipTierItems: SelectItem[] = [
    { value: "vvip", title: id.vipTiers.vvip! },
    { value: "vip_pimpinan", title: id.vipTiers.vip_pimpinan! },
    { value: "vip_tamu_negara", title: id.vipTiers.vip_tamu_negara! },
    { value: "vip_mitra", title: id.vipTiers.vip_mitra! },
  ];
  const delegateHostItems = (): SelectItem[] => {
    const dId = delegateDeptId();
    const list = dId
      ? hosts().filter((h) => !h.department_id || h.department_id === dId)
      : hosts();
    return list.map((h) => ({
      value: h.id,
      title: h.job_title ? `${h.full_name} (${h.job_title})` : h.full_name,
    }));
  };

  return (
    <View class="gap-5">
      <If
        when={hasAccess()}
        else={
          <AlertBanner
            tone="danger"
            title="Akses Ditolak"
            message="Panel Persetujuan hanya dapat diakses oleh TU / Tuan Rumah atau Admin OPD."
          />
        }
      >
        <Card>
          <SectionHeader
            title={id.approver.title}
            subtitle={id.approver.queueHeading}
            right={
              <RefreshButton
                busy={loading()}
                onPress={() => void loadQueue()}
              />
            }
          />
          <View class="flex-row flex-wrap items-end justify-between gap-3">
            <SegmentTabs
              tabs={[
                { key: "submitted", label: "Menunggu", testID: "approver-tab-submitted" },
                { key: "rescheduled", label: "Jadwal Ulang", testID: "approver-tab-rescheduled" },
                { key: "approved", label: "Disetujui", testID: "approver-tab-approved" },
                { key: "checked_in", label: "Berkunjung" },
                { key: "all", label: "Semua", testID: "approver-tab-all" },
              ]}
              activeKey={statusFilter()}
              onSelect={(k) => {
                statusFilter.set(k);
                void loadQueue();
              }}
            />
            <View class="flex-row flex-wrap items-end gap-2 w-full sm:w-auto">
              <AppInput
                testID="approver-search-input"
                label="Cari kunjungan"
                placeholder="Cari kode / nama Tamu..."
                value={searchFilter()}
                onChange={(v) => searchFilter.set(v)}
                onSubmit={() => void loadQueue()}
                class="flex-1 min-w-0 sm:w-[220px]"
              />
              <AppButton label={id.common.search} onPress={() => void loadQueue()} />
            </View>
          </View>
        </Card>

        <If when={Boolean(error())}>
          <AlertBanner tone="danger" message={error() ?? ""} />
        </If>
        <If when={Boolean(feedback())}>
          <AlertBanner tone="success" message={feedback() ?? ""} />
        </If>
        <If when={scheduleWarnings().length > 0}>
          <View class="gap-2">
            <Each of={scheduleWarnings()}>
              {(w) => (
                <AlertBanner
                  tone="warning"
                  title="Peringatan Jadwal Ulang (Non-Blocking)"
                  message={w().message}
                />
              )}
            </Each>
          </View>
        </If>

        {/* Split Queue & Detail */}
        <View class="flex-row flex-wrap items-start gap-5">
          {/* Left Queue */}
          <Card class="w-full lg:w-[400px]">
            <Text class="text-sm font-bold text-slate-900">
              Daftar Kunjungan ({queue().length})
            </Text>
            <If when={loading()}>
              <Text class="text-xs text-slate-500">{id.common.loading}</Text>
            </If>
            <If when={!loading() && Boolean(loadError())}>
              <AlertBanner tone="danger" message={loadError() ?? ""} />
            </If>
            <If when={!loading() && !loadError() && queue().length === 0}>
              <EmptyState title="Tidak ada permohonan pada tab status ini." />
            </If>
            <View class="gap-2.5">
              <Each of={!loading() && !loadError() ? queue() : []}>
                {(item) => {
                  const isSelected = () => selectedDetail()?.data.id === item().id;
                  return (
                    <View
                      class={`rounded-xl border p-3.5 gap-2 ${
                        isSelected()
                          ? "border-[#0f2d52] bg-sky-50/70"
                          : "border-slate-200 bg-white"
                      }`}
                    >
                      <View class="flex-row flex-wrap items-center justify-between gap-2">
                        <Text class="text-xs font-bold text-[#0f2d52]">
                          {item().visit_code}
                        </Text>
                        <VisitStatusBadge status={item().status} />
                      </View>
                      <Text class="text-sm font-bold text-slate-900">
                        {item().visitor_name}
                      </Text>
                      <Text class="text-xs text-slate-600">
                        {item().purpose_category} · {item().planned_guest_count} orang
                      </Text>
                      <Text class="text-[11px] text-slate-500">
                        {formatTimeRangeId(
                          item().scheduled_start_at,
                          item().scheduled_end_at,
                        )}
                      </Text>
                      <AppButton
                        testID={`approver-select-${item().visit_code}`}
                        label={isSelected() ? "Sedang Dibuka" : "Tinjau Permohonan"}
                        variant={isSelected() ? "primary" : "secondary"}
                        size="sm"
                        onPress={() => void selectVisit(item().id)}
                      />
                    </View>
                  );
                }}
              </Each>
            </View>
          </Card>

          {/* Right Detail */}
          <Card class="flex-1 w-full min-w-0 lg:min-w-[300px]">
            <If when={detailLoading()}>
              <Text class="text-xs text-slate-500">{id.common.loading}</Text>
            </If>
            <If
              when={!loading() && !loadError() && !detailLoading() && Boolean(selectedDetail())}
              else={
                <If when={!detailLoading() && !loading() && !loadError()}>
                  <EmptyState
                    title="Belum Ada Kunjungan Dipilih"
                    description={id.approver.detailPlaceholder}
                  />
                </If>
              }
            >
              <View class="gap-4">
                <View class="flex-row flex-wrap items-start justify-between gap-3 border-b border-slate-200 pb-3">
                  <View class="gap-1">
                    <Text class="text-lg font-bold text-[#0f2d52]">
                      {selectedDetail()?.data.visit_code}
                    </Text>
                    <Text class="text-base font-bold text-slate-900">
                      {selectedDetail()?.data.visitor_name}
                      {selectedDetail()?.data.visitor_origin
                        ? ` · ${selectedDetail()?.data.visitor_origin}`
                        : ""}
                    </Text>
                  </View>
                  <VisitStatusBadge
                    status={selectedDetail()?.data.status ?? "submitted"}
                  />
                </View>

                <View class="gap-1.5 rounded-xl bg-slate-50 border border-slate-200 p-4">
                  <Text class="text-xs text-slate-700">
                    Unit Kerja:{" "}
                    {deptMap()[selectedDetail()?.data.department_id ?? ""] ?? "-"}
                  </Text>
                  <Text class="text-xs text-slate-700">
                    Jadwal:{" "}
                    {formatTimeRangeId(
                      selectedDetail()?.data.scheduled_start_at,
                      selectedDetail()?.data.scheduled_end_at,
                    )}
                  </Text>
                  <Text class="text-xs text-slate-700">
                    Jenis: {id.partyTypes[selectedDetail()?.data.party_type ?? "individual"] ?? "Individu"} (
                    {selectedDetail()?.data.planned_guest_count ?? 1} Tamu)
                  </Text>
                  <Text class="text-xs text-slate-700">
                    Keperluan: {selectedDetail()?.data.purpose_category}
                    {selectedDetail()?.data.purpose_detail
                      ? ` — ${selectedDetail()?.data.purpose_detail}`
                      : ""}
                  </Text>
                  <Text class="text-xs text-slate-600">
                    Kontak Tersamarkan:{" "}
                    {selectedDetail()?.data.visitor_phone_masked ?? "-"} · Identitas:{" "}
                    {selectedDetail()?.data.id_doc_number_masked ?? "-"}
                  </Text>
                  <If when={Boolean(selectedDetail()?.data.meeting_room_id)}>
                    <Text class="text-xs font-semibold text-[#0f2d52]">
                      {id.glossary.meetingRoom}:{" "}
                      {roomMap()[selectedDetail()?.data.meeting_room_id ?? ""]?.name ??
                        selectedDetail()?.data.meeting_room_id}
                    </Text>
                  </If>
                  <If when={Boolean(selectedDetail()?.data.is_vip)}>
                    <View class="mt-1 rounded-lg border border-amber-300 bg-amber-50 p-2.5 gap-1">
                      <View class="flex-row items-center gap-2">
                        <Badge
                          label={
                            id.vipTiers[selectedDetail()?.data.vip_tier ?? "vip_pimpinan"] ??
                            "VIP"
                          }
                          tone="warning"
                        />
                        <If when={Boolean(selectedDetail()?.data.parking_slot)}>
                          <Text class="text-xs font-semibold text-amber-950">
                            Parkir: {selectedDetail()?.data.parking_slot}
                          </Text>
                        </If>
                      </View>
                      <If when={Boolean(selectedDetail()?.data.protocol_notes)}>
                        <Text class="text-xs text-amber-900">
                          Protokol: {selectedDetail()?.data.protocol_notes}
                        </Text>
                      </If>
                    </View>
                  </If>
                </View>

                {/* Attachment Previews */}
                <View class="flex-row flex-wrap gap-2">
                  <If when={Boolean(selectedDetail()?.data.has_letter)}>
                    <AppButton
                      testID="approver-preview-letter-btn"
                      label={id.approver.previewLetterBtn}
                      variant="secondary"
                      size="sm"
                      onPress={() =>
                        void openExternalUrl(
                          agencyAttachmentUrl(
                            selectedDetail()?.data.id ?? "",
                            "letter",
                          ),
                        )
                      }
                    />
                  </If>
                  <If when={Boolean(selectedDetail()?.data.has_photo)}>
                    <AppButton
                      testID="approver-preview-photo-btn"
                      label={id.approver.previewPhotoBtn}
                      variant="secondary"
                      size="sm"
                      onPress={() =>
                        void openExternalUrl(
                          agencyAttachmentUrl(
                            selectedDetail()?.data.id ?? "",
                            "photo",
                          ),
                        )
                      }
                    />
                  </If>
                </View>

                {/* Rombongan Members */}
                <If when={(selectedDetail()?.members.length ?? 0) > 0}>
                  <View class="gap-1.5">
                    <Text class="text-xs font-bold text-slate-800">
                      Anggota Rombongan ({selectedDetail()?.members.length})
                    </Text>
                    <Each of={selectedDetail()?.members ?? []}>
                      {(m) => (
                        <Text class="text-xs text-slate-700">
                          • {m().full_name}
                          {m().title_or_role ? ` (${m().title_or_role})` : ""}
                        </Text>
                      )}
                    </Each>
                  </View>
                </If>

                {/* Decision Buttons */}
                <If when={canDecide()}>
                  <View class="flex-row flex-wrap gap-2 border-t border-slate-200 pt-3">
                    <AppButton
                      testID="approver-action-approve"
                      label={id.approver.approveAction}
                      variant="success"
                      size="sm"
                      onPress={() => {
                        modalError.set(null);
                        approveLocationId.set(
                          selectedDetail()?.data.location_id ??
                            locations()[0]?.id ??
                            null,
                        );
                        approveRoomId.set(selectedDetail()?.data.meeting_room_id ?? null);
                        approveForceRoomConflict.set(false);
                        approveIsVip.set(Boolean(selectedDetail()?.data.is_vip));
                        approveVipTier.set(selectedDetail()?.data.vip_tier ?? "vip_pimpinan");
                        approveProtocolOfficerId.set(
                          selectedDetail()?.data.protocol_officer_user_id ?? null,
                        );
                        approveParkingSlot.set(selectedDetail()?.data.parking_slot ?? "");
                        approveProtocolNotes.set(selectedDetail()?.data.protocol_notes ?? "");
                        approveNote.set("");
                        approveOpen.set(true);
                      }}
                    />
                    <AppButton
                      testID="approver-action-protocol"
                      label="Ruang & Protokol VIP"
                      variant="secondary"
                      size="sm"
                      onPress={() => {
                        modalError.set(null);
                        const d = selectedDetail()?.data;
                        protoIsVip.set(Boolean(d?.is_vip));
                        protoVipTier.set(d?.vip_tier ?? "vip_pimpinan");
                        protoOfficerId.set(d?.protocol_officer_user_id ?? null);
                        protoRoomId.set(d?.meeting_room_id ?? null);
                        protoForceConflict.set(false);
                        protoParkingSlot.set(d?.parking_slot ?? "");
                        protoNotes.set(d?.protocol_notes ?? "");
                        protocolOpen.set(true);
                      }}
                    />
                    <AppButton
                      testID="approver-action-reschedule"
                      label={id.approver.rescheduleAction}
                      variant="warning"
                      size="sm"
                      onPress={() => {
                        modalError.set(null);
                        const startParts = splitIsoToDateAndTime(
                          selectedDetail()?.data.scheduled_start_at,
                        );
                        const endParts = splitIsoToDateAndTime(
                          selectedDetail()?.data.scheduled_end_at,
                        );
                        reschedDate.set(startParts.date);
                        reschedStart.set(startParts.time);
                        reschedEnd.set(endParts.time);
                        reschedReason.set("");
                        rescheduleOpen.set(true);
                      }}
                    />
                    <AppButton
                      testID="approver-action-delegate"
                      label={id.approver.delegateAction}
                      variant="secondary"
                      size="sm"
                      onPress={() => {
                        modalError.set(null);
                        delegateDeptId.set(
                          selectedDetail()?.data.department_id ?? null,
                        );
                        delegateHostId.set(
                          selectedDetail()?.data.host_user_id ?? null,
                        );
                        delegateNote.set("");
                        delegateOpen.set(true);
                      }}
                    />
                    <AppButton
                      testID="approver-action-reject"
                      label={id.approver.rejectAction}
                      variant="danger"
                      size="sm"
                      onPress={() => {
                        modalError.set(null);
                        rejectReason.set("");
                        rejectOpen.set(true);
                      }}
                    />
                  </View>
                </If>

                {/* Audit Timeline */}
                <View class="gap-2 border-t border-slate-200 pt-3">
                  <Text class="text-xs font-bold text-slate-800">
                    {id.tracking.timelineTitle}
                  </Text>
                  <Each of={selectedDetail()?.events ?? []}>
                    {(ev) => (
                      <View class="rounded-lg bg-slate-50 border border-slate-200 px-3 py-2 gap-0.5">
                        <View class="flex-row flex-wrap items-center justify-between gap-2">
                          <Text class="text-xs font-semibold text-slate-900">
                            {id.eventLabels[ev().event_type] ?? ev().event_type}
                          </Text>
                          <Text class="text-[11px] text-slate-500">
                            {formatDateTimeId(ev().created_at)}
                          </Text>
                        </View>
                        <If when={Boolean(ev().note)}>
                          <Text class="text-xs text-slate-600">{ev().note}</Text>
                        </If>
                      </View>
                    )}
                  </Each>
                </View>
              </View>
            </If>
          </Card>
        </View>

        {/* Approve Modal */}
        <ModalDialog
          open={approveOpen()}
          title={id.approver.approveAction}
          onClose={() => approveOpen.set(false)}
          footer={
            <>
              <AppButton
                label={id.common.cancel}
                variant="secondary"
                onPress={() => approveOpen.set(false)}
              />
              <AppButton
                testID="approver-confirm-approve-btn"
                label="Setujui & Terbitkan Tiket QR"
                variant="success"
                busy={actionBusy()}
                onPress={() => void handleApprove()}
              />
            </>
          }
        >
          <If when={Boolean(modalError())}>
            <AlertBanner tone="danger" message={modalError() ?? ""} />
          </If>
          <AppSelect
            label={`${id.glossary.location} Penerimaan (${id.common.optionalField})`}
            cleanable
            items={locItems()}
            value={approveLocationId()}
            onChange={(v) => approveLocationId.set(v)}
          />
          <AppSelect
            label={`${id.glossary.meetingRoom} (${id.common.optionalField})`}
            cleanable
            items={roomItems()}
            value={approveRoomId()}
            onChange={(v) => approveRoomId.set(v)}
          />
          <If when={Boolean(approveRoomId())}>
            <AppSwitch
              checked={approveForceRoomConflict()}
              label="Izinkan meski jadwal Ruang Rapat beririsan (Force)"
              onChange={(v) => approveForceRoomConflict.set(v)}
            />
          </If>
          <AppSwitch
            checked={approveIsVip()}
            label="Tandai sebagai Tamu VIP & Aktifkan Protokol Prioritas"
            onChange={(v) => approveIsVip.set(v)}
          />
          <If when={approveIsVip()}>
            <AppSelect
              label="Tingkat VIP"
              items={vipTierItems}
              value={approveVipTier()}
              onChange={(v) => approveVipTier.set(v)}
            />
            <AppSelect
              label="Petugas Protokol"
              cleanable
              items={allHostItems()}
              value={approveProtocolOfficerId()}
              onChange={(v) => approveProtocolOfficerId.set(v)}
            />
            <AppInput
              label="Slot Parkir VIP"
              value={approveParkingSlot()}
              placeholder="Contoh: VIP-01 Depan Lobi"
              onChange={(v) => approveParkingSlot.set(v)}
            />
            <AppInput
              label="Catatan Protokol & Pengamanan"
              multiline
              value={approveProtocolNotes()}
              onChange={(v) => approveProtocolNotes.set(v)}
            />
          </If>
          <AppInput
            label="Catatan Persetujuan (Opsional)"
            multiline
            value={approveNote()}
            onChange={(v) => approveNote.set(v)}
          />
        </ModalDialog>

        {/* Protocol / Room Modal */}
        <ModalDialog
          open={protocolOpen()}
          title="Pengaturan Ruang Rapat & Protokol Tamu VIP"
          onClose={() => protocolOpen.set(false)}
          footer={
            <>
              <AppButton
                label={id.common.cancel}
                variant="secondary"
                onPress={() => protocolOpen.set(false)}
              />
              <AppButton
                testID="approver-save-protocol-btn"
                label="Simpan Protokol & Kirim Notifikasi"
                variant="primary"
                busy={actionBusy()}
                onPress={() => void handleSaveProtocol()}
              />
            </>
          }
        >
          <If when={Boolean(modalError())}>
            <AlertBanner tone="danger" message={modalError() ?? ""} />
          </If>
          <AppSelect
            testID="approver-proto-room-select"
            label={id.glossary.meetingRoom}
            cleanable
            items={roomItems()}
            value={protoRoomId()}
            onChange={(v) => protoRoomId.set(v)}
          />
          <AppSwitch
            checked={protoForceConflict()}
            label="Izinkan alokasi ruang jika ada bentrok jadwal"
            onChange={(v) => protoForceConflict.set(v)}
          />
          <AppSwitch
            testID="approver-proto-vip-switch"
            checked={protoIsVip()}
            label="Status Tamu VIP (Notifikasi Prioritas ke Resepsionis & Protokol)"
            onChange={(v) => protoIsVip.set(v)}
          />
          <If when={protoIsVip()}>
            <AppSelect
              label="Kategori VIP"
              items={vipTierItems}
              value={protoVipTier()}
              onChange={(v) => protoVipTier.set(v)}
            />
            <AppSelect
              label="Petugas Protokol"
              cleanable
              items={allHostItems()}
              value={protoOfficerId()}
              onChange={(v) => protoOfficerId.set(v)}
            />
            <AppInput
              testID="approver-proto-parking-input"
              label="Slot Parkir Khusus"
              value={protoParkingSlot()}
              placeholder="Contoh: VIP-01"
              onChange={(v) => protoParkingSlot.set(v)}
            />
            <AppInput
              testID="approver-proto-notes-input"
              label="Catatan Protokol & Pengamanan"
              multiline
              value={protoNotes()}
              onChange={(v) => protoNotes.set(v)}
            />
          </If>
        </ModalDialog>

        {/* Reject Modal */}
        <ModalDialog
          open={rejectOpen()}
          title={id.approver.rejectAction}
          onClose={() => rejectOpen.set(false)}
          footer={
            <>
              <AppButton
                label={id.common.cancel}
                variant="secondary"
                onPress={() => rejectOpen.set(false)}
              />
              <AppButton
                testID="approver-confirm-reject-btn"
                label="Tolak Permohonan"
                variant="danger"
                busy={actionBusy()}
                onPress={() => void handleReject()}
              />
            </>
          }
        >
          <If when={Boolean(modalError())}>
            <AlertBanner tone="danger" message={modalError() ?? ""} />
          </If>
          <AppInput
            testID="approver-reject-reason-input"
            label={id.approver.rejectReasonLabel}
            required
            multiline
            value={rejectReason()}
            placeholder="Jelaskan alasan penolakan secara sopan dan informatif..."
            onChange={(v) => rejectReason.set(v)}
          />
        </ModalDialog>

        {/* Reschedule Modal */}
        <ModalDialog
          open={rescheduleOpen()}
          title={id.approver.rescheduleAction}
          onClose={() => rescheduleOpen.set(false)}
          footer={
            <>
              <AppButton
                label={id.common.cancel}
                variant="secondary"
                onPress={() => rescheduleOpen.set(false)}
              />
              <AppButton
                testID="approver-confirm-resched-btn"
                label="Kirim Usulan Jadwal Baru"
                variant="warning"
                busy={actionBusy()}
                onPress={() => void handleReschedule()}
              />
            </>
          }
        >
          <If when={Boolean(modalError())}>
            <AlertBanner tone="danger" message={modalError() ?? ""} />
          </If>
          <AppInput
            label="Tanggal Baru (YYYY-MM-DD)"
            required
            value={reschedDate()}
            onChange={(v) => reschedDate.set(v)}
          />
          <View class="flex-row gap-3">
            <AppInput
              label="Jam Mulai (HH:MM)"
              required
              value={reschedStart()}
              onChange={(v) => reschedStart.set(v)}
              class="flex-1"
            />
            <AppInput
              label="Jam Selesai (HH:MM)"
              required
              value={reschedEnd()}
              onChange={(v) => reschedEnd.set(v)}
              class="flex-1"
            />
          </View>
          <AppInput
            label="Alasan / Catatan Penjadwalan Ulang"
            multiline
            value={reschedReason()}
            onChange={(v) => reschedReason.set(v)}
          />
        </ModalDialog>

        {/* Delegate Modal */}
        <ModalDialog
          open={delegateOpen()}
          title={id.approver.delegateAction}
          onClose={() => delegateOpen.set(false)}
          footer={
            <>
              <AppButton
                label={id.common.cancel}
                variant="secondary"
                onPress={() => delegateOpen.set(false)}
              />
              <AppButton
                testID="approver-confirm-delegate-btn"
                label="Simpan Pelimpahan"
                busy={actionBusy()}
                onPress={() => void handleDelegate()}
              />
            </>
          }
        >
          <If when={Boolean(modalError())}>
            <AlertBanner tone="danger" message={modalError() ?? ""} />
          </If>
          <AppSelect
            label={`${id.glossary.department} Tujuan`}
            required
            items={deptItems()}
            value={delegateDeptId()}
            onChange={(v) => {
              delegateDeptId.set(v);
              delegateHostId.set(null);
            }}
          />
          <AppSelect
            label={`${id.glossary.host} Tujuan (${id.common.optionalField})`}
            searchable
            cleanable
            items={delegateHostItems()}
            value={delegateHostId()}
            onChange={(v) => delegateHostId.set(v)}
          />
          <AppInput
            label="Catatan Pelimpahan"
            multiline
            value={delegateNote()}
            onChange={(v) => delegateNote.set(v)}
          />
        </ModalDialog>
      </If>
    </View>
  );
}
