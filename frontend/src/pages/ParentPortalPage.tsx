import { untracked, signal, Text, View, type JSX } from "nsh";
import type { SelectItem } from "nsh/base";

import {
  ApiError,
  createParentAgency,
  createParentAgencyAdmin,
  deleteParentAgency,
  getParentAgencyDetail,
  getParentIkmReport,
  getParentReportOverview,
  listParentAgencies,
  listParentAuditLogs,
  updateParentAgency,
} from "../api/client";
import type {
  AuditLogView,
  ParentAgencyDetailResponse,
  ParentAgencyView,
  ParentIkmReport,
  ParentReportOverview,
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
} from "../components/ui";
import { id } from "../i18n/id";
import { formatDateTimeId } from "../platform/format";
import { currentUser } from "../state/session";

type ParentTab = "overview" | "agencies" | "audit_logs";

export function ParentPortalPage(): JSX.Element {
  const user = () => currentUser();
  const isSuperAdmin = () => user()?.role === "super_admin";
  const hasAccess = () => {
    const u = user();
    return (
      u?.role === "super_admin" ||
      (u?.role === "executive" && !u.agency_id)
    );
  };

  const activeTab = signal<ParentTab>("overview");
  const error = signal<string | null>(null);
  const feedback = signal<string | null>(null);

  // Overview state
  const fromDate = signal("");
  const toDate = signal("");
  const filterAgencyId = signal<string | null>(null);
  const overview = signal<ParentReportOverview | null>(null);
  const ikmReport = signal<ParentIkmReport | null>(null);
  const overviewError = signal<string | null>(null);
  const overviewLoading = signal(false);

  // Agencies management
  const agencies = signal<ParentAgencyView[]>([]);
  const agencySearch = signal("");
  const agenciesError = signal<string | null>(null);
  const agenciesLoading = signal(false);

  // Create/Edit OPD modal
  const agencyModalOpen = signal(false);
  const editingAgency = signal<ParentAgencyView | null>(null);
  const agSlug = signal("");
  const agName = signal("");
  const agShort = signal("");
  const agRetention = signal("365");
  const agRequireLetter = signal(true);
  const agUseBadge = signal(true);
  const agActive = signal(true);
  const agBusy = signal(false);
  const agModalError = signal<string | null>(null);

  // Agency Detail & Admin Awal modal
  const agencyDetailOpen = signal(false);
  const agencyDetail = signal<ParentAgencyDetailResponse | null>(null);
  const admFullName = signal("");
  const admEmail = signal("");
  const admNip = signal("");
  const admJobTitle = signal("");
  const admPassword = signal("");
  const admBusy = signal(false);
  const admError = signal<string | null>(null);

  // Audit Logs
  const auditLogs = signal<AuditLogView[]>([]);
  const auditAgencyId = signal<string | null>(null);
  const auditAction = signal("");
  const auditTargetType = signal<string | null>(null);
  const auditSearch = signal("");
  const auditError = signal<string | null>(null);
  const auditLoading = signal(false);

  async function loadOverview(): Promise<void> {
    overviewLoading.set(true);
    overviewError.set(null);
    try {
      const [res, ikm] = await Promise.all([
        getParentReportOverview({
          from: fromDate().trim() || undefined,
          to: toDate().trim() || undefined,
          agency_id: filterAgencyId(),
        }),
        getParentIkmReport({
          from: fromDate().trim() || undefined,
          to: toDate().trim() || undefined,
          agency_id: filterAgencyId(),
        }),
      ]);
      overview.set(res);
      ikmReport.set(ikm);
    } catch (err) {
      overviewError.set(
        err instanceof ApiError ? err.firstError() : "Gagal memuat overview lintas OPD.",
      );
    } finally {
      overviewLoading.set(false);
    }
  }

  async function loadAgencies(): Promise<void> {
    agenciesLoading.set(true);
    agenciesError.set(null);
    try {
      const list = await listParentAgencies({
        q: agencySearch().trim() || undefined,
      });
      agencies.set(list);
    } catch (err) {
      agenciesError.set(
        err instanceof ApiError ? err.firstError() : "Gagal memuat daftar OPD.",
      );
    } finally {
      agenciesLoading.set(false);
    }
  }

  async function loadAuditLogs(): Promise<void> {
    auditLoading.set(true);
    auditError.set(null);
    try {
      const logs = await listParentAuditLogs({
        agency_id: auditAgencyId(),
        action: auditAction().trim() || undefined,
        target_type: auditTargetType(),
        search: auditSearch().trim() || undefined,
        limit: 80,
      });
      auditLogs.set(logs);
    } catch (err) {
      auditError.set(
        err instanceof ApiError ? err.firstError() : "Gagal memuat Audit Log global.",
      );
    } finally {
      auditLoading.set(false);
    }
  }

  async function initParentPortal(): Promise<void> {
    if (!hasAccess()) return;
    error.set(null);
    await Promise.all([loadOverview(), loadAgencies(), loadAuditLogs()]);
  }

  untracked(() => {
    void initParentPortal();
  });

  function openCreateAgency(): void {
    editingAgency.set(null);
    agSlug.set("");
    agName.set("");
    agShort.set("");
    agRetention.set("365");
    agRequireLetter.set(true);
    agUseBadge.set(true);
    agActive.set(true);
    agModalError.set(null);
    agencyModalOpen.set(true);
  }

  function openEditAgency(ag: ParentAgencyView): void {
    editingAgency.set(ag);
    agSlug.set(ag.slug);
    agName.set(ag.name);
    agShort.set(ag.short_name);
    agRetention.set(String(ag.pii_retention_days));
    agRequireLetter.set(ag.require_letter_for_group);
    agUseBadge.set(ag.use_visitor_badge);
    agActive.set(ag.is_active);
    agModalError.set(null);
    agencyModalOpen.set(true);
  }

  async function handleSaveAgency(): Promise<void> {
    agModalError.set(null);
    if (!agSlug().trim() || !agName().trim() || !agShort().trim()) {
      agModalError.set("Slug, nama lengkap OPD, dan singkatan wajib diisi.");
      return;
    }
    const retention = Number.parseInt(agRetention(), 10);
    agBusy.set(true);
    try {
      const ed = editingAgency();
      if (ed) {
        await updateParentAgency(ed.id, {
          slug: agSlug().trim().toLowerCase(),
          name: agName().trim(),
          short_name: agShort().trim(),
          pii_retention_days: Number.isFinite(retention) ? retention : 365,
          require_letter_for_group: agRequireLetter(),
          use_visitor_badge: agUseBadge(),
          is_active: agActive(),
        });
        feedback.set(`OPD ${agName().trim()} berhasil diperbarui.`);
      } else {
        await createParentAgency({
          slug: agSlug().trim().toLowerCase(),
          name: agName().trim(),
          short_name: agShort().trim(),
          pii_retention_days: Number.isFinite(retention) ? retention : 365,
          require_letter_for_group: agRequireLetter(),
          use_visitor_badge: agUseBadge(),
          is_active: agActive(),
        });
        feedback.set(`OPD baru ${agName().trim()} berhasil ditambahkan.`);
      }
      agencyModalOpen.set(false);
      await Promise.all([loadAgencies(), loadOverview()]);
    } catch (err) {
      agModalError.set(
        err instanceof ApiError ? err.firstError() : "Gagal menyimpan data OPD.",
      );
    } finally {
      agBusy.set(false);
    }
  }

  async function handleDeleteAgency(ag: ParentAgencyView): Promise<void> {
    error.set(null);
    try {
      await deleteParentAgency(ag.id);
      feedback.set(`OPD ${ag.name} dihapus.`);
      await Promise.all([loadAgencies(), loadOverview()]);
    } catch (err) {
      error.set(
        err instanceof ApiError ? err.firstError() : "Gagal menghapus OPD.",
      );
    }
  }

  async function openAgencyAdminModal(ag: ParentAgencyView): Promise<void> {
    admError.set(null);
    admFullName.set("");
    admEmail.set("");
    admNip.set("");
    admJobTitle.set("Admin OPD");
    admPassword.set("");
    try {
      const detail = await getParentAgencyDetail(ag.id);
      agencyDetail.set(detail);
      agencyDetailOpen.set(true);
    } catch (err) {
      error.set(
        err instanceof ApiError ? err.firstError() : "Gagal memuat detail admin OPD.",
      );
    }
  }

  async function handleCreateAdminUser(): Promise<void> {
    const det = agencyDetail();
    if (!det) return;
    admError.set(null);
    if (!admFullName().trim() || !admEmail().trim() || !admPassword()) {
      admError.set("Nama lengkap, email dinas, dan kata sandi wajib diisi.");
      return;
    }
    admBusy.set(true);
    try {
      await createParentAgencyAdmin(det.data.id, {
        full_name: admFullName().trim(),
        email: admEmail().trim(),
        nip: admNip().trim() || null,
        job_title: admJobTitle().trim() || null,
        password: admPassword(),
      });
      const updated = await getParentAgencyDetail(det.data.id);
      agencyDetail.set(updated);
      admFullName.set("");
      admEmail.set("");
      admNip.set("");
      admPassword.set("");
      feedback.set(`Admin OPD untuk ${det.data.short_name} berhasil dibuat.`);
      await loadAgencies();
    } catch (err) {
      admError.set(
        err instanceof ApiError ? err.firstError() : "Gagal membuat akun Admin OPD.",
      );
    } finally {
      admBusy.set(false);
    }
  }

  const agencySelectItems = (): SelectItem[] =>
    agencies().map((a) => ({ value: a.id, title: `${a.short_name} — ${a.name}` }));

  return (
    <View class="gap-5">
      <If
        when={hasAccess()}
        else={
          <AlertBanner
            tone="danger"
            title="Akses Ditolak"
            message="Portal Induk hanya dapat diakses oleh Super Admin Portal Induk atau Pimpinan Portal Induk."
          />
        }
      >
        <Card>
          <SectionHeader
            title={isSuperAdmin() ? id.parent.title : "Ringkasan lintas OPD"}
            subtitle={isSuperAdmin() ? "Kelola OPD dan tinjau aktivitas portal." : "Pantau kinerja layanan kunjungan seluruh OPD."}
          />
          <AlertBanner tone="info" message={id.parent.privacyNotice} />
          <SegmentTabs
            tabs={[
              { key: "overview", label: id.parent.tabOverview, testID: "parent-tab-overview" },
              { key: "agencies", label: isSuperAdmin() ? id.parent.tabAgencies : "Daftar OPD", testID: "parent-tab-agencies" },
              { key: "audit_logs", label: id.parent.tabAuditLogs, testID: "parent-tab-audit" },
            ]}
            activeKey={activeTab()}
            onSelect={(k) => activeTab.set(k as ParentTab)}
          />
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

        {/* TAB 1: DASHBOARD AGREGAT LINTAS OPD */}
        <If when={activeTab() === "overview"}>
          <Card>
            <SectionHeader title="Filter Periode & OPD" />
            <View class="flex-row flex-wrap items-end gap-3">
              <AppInput
                label="Dari Tanggal"
                value={fromDate()}
                placeholder="YYYY-MM-DD"
                onChange={(v) => fromDate.set(v)}
                class="w-[150px]"
              />
              <AppInput
                label="Sampai Tanggal"
                value={toDate()}
                placeholder="YYYY-MM-DD"
                onChange={(v) => toDate.set(v)}
                class="w-[150px]"
              />
              <AppSelect
                label="Filter OPD"
                cleanable
                items={agencySelectItems()}
                value={filterAgencyId()}
                placeholder="Semua OPD"
                onChange={(v) => filterAgencyId.set(v)}
                class="flex-1 min-w-[220px]"
              />
              <AppButton
                testID="parent-refresh-overview"
                label="Terapkan"
                onPress={() => void loadOverview()}
              />
            </View>
          </Card>

          <If when={Boolean(overviewError())}>
            <AlertBanner tone="danger" message={overviewError() ?? ""} />
          </If>
          <If when={overviewLoading()}>
            <Card>
              <Text class="text-sm text-slate-500">{id.common.loading}</Text>
            </Card>
          </If>

          <If when={!overviewLoading() && !overviewError() && Boolean(overview())}>
            <View class="flex-row flex-wrap gap-3">
              <StatCard
                label="OPD Terdaftar"
                value={overview()?.totals.total_agencies ?? 0}
                hint={`Aktif: ${overview()?.totals.active_agencies ?? 0} instansi`}
                tone="navy"
              />
              <StatCard
                label="Total Kunjungan Lintas OPD"
                value={overview()?.totals.total_visits ?? 0}
                hint={`Terjadwal ${overview()?.totals.scheduled_ratio_percent ?? 0}% · Walk-in ${overview()?.totals.walk_in_ratio_percent ?? 0}%`}
                tone="sky"
              />
              <StatCard
                label="Total Tamu Aktual"
                value={overview()?.totals.total_actual_guests ?? 0}
                hint={`Persetujuan: ${overview()?.totals.approval_rate_percent ?? 0}%`}
                tone="emerald"
              />
              <StatCard
                label="Tutup Otomatis / Anonimisasi"
                value={overview()?.totals.auto_closed_unreported_count ?? 0}
                hint={`Dianonimkan UU PDP: ${overview()?.totals.anonymized_count ?? 0}`}
                tone="amber"
              />
              <StatCard
                label="IKM Lintas OPD"
                value={
                  overview()?.ikm_summary.respondent_count
                    ? overview()!.ikm_summary.ikm_value.toFixed(2)
                    : "-"
                }
                hint={
                  overview()?.ikm_summary.service_grade
                    ? `Mutu ${overview()?.ikm_summary.service_grade} (${overview()?.ikm_summary.service_label}) · ${overview()?.ikm_summary.respondent_count} responden`
                    : "Belum ada responden survei"
                }
                tone="emerald"
              />
            </View>

            <If when={Boolean(ikmReport())}>
              <Card>
                <SectionHeader
                  title="Rekapitulasi Indeks Kepuasan Masyarakat (IKM) Lintas OPD"
                  subtitle={`Responden: ${ikmReport()?.respondent_count ?? 0} dari ${ikmReport()?.eligible_visit_count ?? 0} kunjungan selesai (${ikmReport()?.response_rate_percent ?? 0}%)`}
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
                  <View class="flex-1 min-w-[280px] gap-2">
                    <Text class="text-xs font-bold text-slate-700">Rata-Rata 9 Unsur PermenPANRB 14/2017</Text>
                    <Each of={ikmReport()?.elements ?? []}>
                      {(el) => (
                        <View class="flex-row flex-wrap items-center justify-between border-b border-slate-100 pb-1.5">
                          <Text class="text-xs text-slate-800">
                            {el().code}. {el().label}
                          </Text>
                          <Text class="text-xs font-bold text-[#0f2d52]">
                            {el().average_score.toFixed(2)}
                          </Text>
                        </View>
                      )}
                    </Each>
                  </View>
                  <View class="flex-1 min-w-[260px] gap-2">
                    <Text class="text-xs font-bold text-slate-700">Peringkat IKM per OPD</Text>
                    <Each of={ikmReport()?.by_agency ?? []}>
                      {(ag) => (
                        <View class="flex-row flex-wrap items-center justify-between border-b border-slate-100 pb-1.5 gap-2">
                          <Text class="text-xs text-slate-800">
                            {ag().short_name} ({ag().respondent_count} resp.)
                          </Text>
                          <Badge
                            label={
                              ag().service_grade
                                ? `${ag().ikm_value.toFixed(2)} · Mutu ${ag().service_grade}`
                                : "Belum ada data"
                            }
                            tone={ag().service_grade ? "success" : "neutral"}
                          />
                        </View>
                      )}
                    </Each>
                  </View>
                </View>
              </Card>
            </If>

            <Card>
              <SectionHeader title="Peringkat & Kinerja Kunjungan per OPD (Tanpa PII)" />
              <If when={(overview()?.by_agency.length ?? 0) === 0}>
                <EmptyState title={id.common.noData} />
              </If>
              <View class="gap-2.5">
                <Each of={overview()?.by_agency ?? []}>
                  {(ag) => (
                    <View class="rounded-xl border border-slate-200 bg-slate-50 p-3.5 flex-row flex-wrap items-center justify-between gap-3">
                      <View class="gap-0.5 flex-1 min-w-[220px]">
                        <View class="flex-row items-center gap-2">
                          <Text class="flex-1 text-sm font-bold text-[#0f2d52]">
                            {ag().short_name} — {ag().name}
                          </Text>
                          <Badge
                            label={ag().is_active ? id.common.active : id.common.inactive}
                            tone={ag().is_active ? "success" : "neutral"}
                          />
                        </View>
                        <Text class="text-xs text-slate-600">
                          Terjadwal {ag().scheduled_count} · Tamu Langsung {ag().walk_in_count} · Tutup EOD{" "}
                          {ag().auto_closed_unreported_count} · Persetujuan{" "}
                          {ag().approval_rate_percent}%
                        </Text>
                      </View>
                      <View class="flex-row flex-wrap gap-2">
                        <Badge label={`${ag().total_visits} kunjungan`} tone="info" />
                        <Badge label={`${ag().total_actual_guests} tamu`} tone="success" />
                      </View>
                    </View>
                  )}
                </Each>
              </View>
            </Card>
          </If>
        </If>

        {/* TAB 2: MANAJEMEN OPD & ADMIN AWAL */}
        <If when={activeTab() === "agencies"}>
          <Card>
            <SectionHeader
              title="Daftar OPD Multi-Instansi"
              right={
                <If when={isSuperAdmin()}>
                  <AppButton
                    testID="parent-add-agency-btn"
                    label={id.parent.addAgencyBtn}
                    size="sm"
                    onPress={openCreateAgency}
                  />
                </If>
              }
            />
            <View class="flex-row flex-wrap items-end gap-3">
              <AppInput
                testID="parent-agency-search"
                placeholder="Cari slug, nama, atau singkatan OPD..."
                value={agencySearch()}
                onChange={(v) => agencySearch.set(v)}
                onSubmit={() => void loadAgencies()}
                class="flex-1 min-w-[240px]"
              />
              <AppButton label={id.common.search} onPress={() => void loadAgencies()} />
            </View>

            <If when={Boolean(agenciesError())}>
              <AlertBanner tone="danger" message={agenciesError() ?? ""} />
            </If>
            <If when={agenciesLoading()}>
              <Text class="text-xs text-slate-500">{id.common.loading}</Text>
            </If>
            <View class="gap-3">
              <If when={!agenciesLoading() && !agenciesError() && agencies().length === 0}>
                <EmptyState title="Tidak ada OPD yang sesuai." />
              </If>
              <Each of={!agenciesLoading() && !agenciesError() ? agencies() : []}>
                {(ag) => (
                  <View class="rounded-xl border border-slate-300 bg-slate-50/70 p-4 flex-row flex-wrap items-center justify-between gap-3">
                    <View class="gap-1 flex-1 min-w-[240px]">
                      <View class="flex-row flex-wrap items-center gap-2">
                        <Text class="flex-1 text-sm font-bold text-[#0f2d52]">
                          {ag().short_name} — {ag().name}
                        </Text>
                        <Badge
                          label={ag().is_active ? id.common.active : id.common.inactive}
                          tone={ag().is_active ? "success" : "neutral"}
                        />
                      </View>
                      <Text class="text-xs text-slate-600">
                        Slug: /{ag().slug} · Retensi PII: {ag().pii_retention_days} hari ·{" "}
                        {ag().department_count} Unit Kerja · {ag().location_count} Lokasi ·{" "}
                        {ag().admin_count} Admin OPD
                      </Text>
                    </View>

                    <View class="flex-row flex-wrap gap-2">
                      <AppButton
                        testID={`parent-manage-admins-${ag().slug}`}
                        label={
                          isSuperAdmin() ? "Admin OPD & Detail" : "Lihat Admin OPD"
                        }
                        variant="secondary"
                        size="sm"
                        onPress={() => void openAgencyAdminModal(ag())}
                      />
                      <If when={isSuperAdmin()}>
                        <AppButton
                          label={id.common.edit}
                          variant="secondary"
                          size="sm"
                          onPress={() => openEditAgency(ag())}
                        />
                        <AppButton
                          label={id.common.delete}
                          variant="danger"
                          size="sm"
                          onPress={() => void handleDeleteAgency(ag())}
                        />
                      </If>
                    </View>
                  </View>
                )}
              </Each>
            </View>
          </Card>
        </If>

        {/* TAB 3: AUDIT LOG GLOBAL */}
        <If when={activeTab() === "audit_logs"}>
          <Card>
            <SectionHeader title={id.parent.tabAuditLogs} />
            <View class="flex-row flex-wrap items-end gap-3">
              <AppSelect
                label="OPD"
                cleanable
                items={agencySelectItems()}
                value={auditAgencyId()}
                placeholder="Semua OPD"
                onChange={(v) => auditAgencyId.set(v)}
                class="flex-1 min-w-[200px]"
              />
              <AppSelect
                label="Tipe Target"
                cleanable
                items={[
                  { value: "visit", title: "visit (Kunjungan)" },
                  { value: "agency", title: "agency (OPD)" },
                  { value: "department", title: "department (Unit Kerja)" },
                  { value: "location", title: "location (Lokasi)" },
                  { value: "user", title: "user (Pegawai)" },
                ]}
                value={auditTargetType()}
                placeholder="Semua Target"
                onChange={(v) => auditTargetType.set(v)}
                class="w-[200px]"
              />
              <AppInput
                label="Aksi"
                value={auditAction()}
                placeholder="Contoh: visit.pii_unmasked"
                onChange={(v) => auditAction.set(v)}
                class="w-[210px]"
              />
              <AppInput
                label="Kata Kunci"
                value={auditSearch()}
                placeholder="Cari aksi / target"
                onChange={(v) => auditSearch.set(v)}
                class="w-[180px]"
              />
              <AppButton
                testID="parent-filter-audit-btn"
                label="Filter Log"
                onPress={() => void loadAuditLogs()}
              />
            </View>

            <If when={Boolean(auditError())}>
              <AlertBanner tone="danger" message={auditError() ?? ""} />
            </If>
            <If when={auditLoading()}>
              <Text class="text-xs text-slate-500">{id.common.loading}</Text>
            </If>
            <If when={!auditLoading() && !auditError() && auditLogs().length === 0}>
              <EmptyState title="Tidak ada catatan Audit Log sesuai filter." />
            </If>

            <View class="gap-2.5">
              <Each of={!auditLoading() && !auditError() ? auditLogs() : []}>
                {(log) => (
                  <View class="rounded-xl border border-slate-200 bg-slate-50 p-3.5 gap-1">
                    <View class="gap-1">
                      <View class="flex-row flex-wrap items-center gap-2">
                        <Badge label={log().action} tone="info" />
                        <If when={Boolean(log().agency_short_name)}>
                          <Badge label={log().agency_short_name ?? ""} tone="neutral" />
                        </If>
                      </View>
                      <Text class="text-xs font-semibold text-slate-700">
                        {log().target_type}
                        {log().target_id ? ` · ${log().target_id}` : ""}
                      </Text>
                      <Text class="text-[11px] text-slate-500">
                        {formatDateTimeId(log().created_at)}
                      </Text>
                    </View>
                    <Text class="text-xs text-slate-700">
                      Pelaku: {log().actor_name ?? "Sistem / Publik"}
                      {log().ip_address ? ` · IP ${log().ip_address}` : ""}
                    </Text>
                    <Text class="text-[11px] font-mono text-slate-600">
                      {JSON.stringify(log().metadata_json)}
                    </Text>
                  </View>
                )}
              </Each>
            </View>
          </Card>
        </If>

        {/* MODAL: CREATE / EDIT OPD */}
        <ModalDialog
          open={agencyModalOpen()}
          title={editingAgency() ? "Ubah Data OPD" : id.parent.addAgencyBtn}
          onClose={() => agencyModalOpen.set(false)}
          footer={
            <>
              <AppButton
                label={id.common.cancel}
                variant="secondary"
                onPress={() => agencyModalOpen.set(false)}
              />
              <AppButton
                testID="parent-save-agency-btn"
                label={id.common.save}
                busy={agBusy()}
                onPress={() => void handleSaveAgency()}
              />
            </>
          }
        >
          <If when={Boolean(agModalError())}>
            <AlertBanner tone="danger" message={agModalError() ?? ""} />
          </If>
          <AppInput
            testID="parent-ag-slug"
            label="Slug URL OPD (Huruf Kecil & Strip)"
            required
            value={agSlug()}
            placeholder="contoh: bapenda"
            onChange={(v) => agSlug.set(v)}
          />
          <AppInput
            testID="parent-ag-name"
            label="Nama Resmi OPD"
            required
            value={agName()}
            placeholder="Badan Pendapatan Daerah"
            onChange={(v) => agName.set(v)}
          />
          <AppInput
            testID="parent-ag-short"
            label="Nama Singkat"
            required
            value={agShort()}
            placeholder="BAPENDA"
            onChange={(v) => agShort.set(v)}
          />
          <AppInput
            label="Masa Retensi PII (Hari)"
            keyboardType="numeric"
            value={agRetention()}
            onChange={(v) => agRetention.set(v)}
          />
          <AppSwitch
            checked={agRequireLetter()}
            label="Wajib Surat Resmi untuk Rombongan"
            onChange={(v) => agRequireLetter.set(v)}
          />
          <AppSwitch
            checked={agUseBadge()}
            label={`Aktifkan Nomor ${id.glossary.visitorBadge}`}
            onChange={(v) => agUseBadge.set(v)}
          />
          <AppSwitch
            checked={agActive()}
            label="OPD Aktif"
            onChange={(v) => agActive.set(v)}
          />
        </ModalDialog>

        {/* MODAL: AGENCY DETAIL & CREATE ADMIN USER */}
        <ModalDialog
          open={agencyDetailOpen()}
          title={
            agencyDetail()
              ? `${agencyDetail()?.data.short_name} — Admin OPD`
              : "Admin OPD"
          }
          subtitle={agencyDetail()?.data.name}
          onClose={() => agencyDetailOpen.set(false)}
          footer={
            <AppButton
              label={id.common.close}
              variant="secondary"
              onPress={() => agencyDetailOpen.set(false)}
            />
          }
        >
          <View class="gap-2">
            <Text class="text-xs font-bold text-slate-800">
              Daftar Admin OPD Terdaftar ({agencyDetail()?.admins.length ?? 0})
            </Text>
            <If when={(agencyDetail()?.admins.length ?? 0) === 0}>
              <EmptyState title="Belum ada akun Admin OPD pada instansi ini." />
            </If>
            <Each of={agencyDetail()?.admins ?? []}>
              {(adm) => (
                <View class="rounded-lg bg-slate-50 border border-slate-200 px-3 py-2">
                  <Text class="text-xs font-bold text-slate-900">
                    {adm().full_name} ({adm().email})
                  </Text>
                  <Text class="text-[11px] text-slate-600">
                    {adm().job_title ?? "Admin OPD"}
                    {adm().nip ? ` · NIP ${adm().nip}` : ""}
                  </Text>
                </View>
              )}
            </Each>
          </View>

          <If when={isSuperAdmin()}>
            <View class="border-t border-slate-200 pt-3 gap-3">
              <Text class="text-sm font-bold text-[#0f2d52]">
                {id.parent.createAdminBtn}
              </Text>
              <If when={Boolean(admError())}>
                <AlertBanner tone="danger" message={admError() ?? ""} />
              </If>
              <AppInput
                testID="parent-admin-name"
                label="Nama Lengkap Admin OPD"
                required
                value={admFullName()}
                onChange={(v) => admFullName.set(v)}
              />
              <AppInput
                testID="parent-admin-email"
                label="Email Dinas Admin OPD"
                required
                keyboardType="email-address"
                value={admEmail()}
                onChange={(v) => admEmail.set(v)}
              />
              <View class="flex-row gap-3">
                <AppInput
                  label="NIP"
                  value={admNip()}
                  onChange={(v) => admNip.set(v)}
                  class="flex-1"
                />
                <AppInput
                  label="Jabatan"
                  value={admJobTitle()}
                  onChange={(v) => admJobTitle.set(v)}
                  class="flex-1"
                />
              </View>
              <AppInput
                testID="parent-admin-password"
                label="Kata Sandi Awal"
                required
                masked
                value={admPassword()}
                onChange={(v) => admPassword.set(v)}
              />
              <AppButton
                testID="parent-create-admin-submit"
                label={id.parent.createAdminBtn}
                variant="success"
                busy={admBusy()}
                onPress={() => void handleCreateAdminUser()}
              />
            </View>
          </If>
        </ModalDialog>
      </If>
    </View>
  );
}
