import { Scroll, signal, Text, untracked, View, type JSX } from "nsh";
import type { SelectItem } from "nsh/base";
import {
  agencyAttachmentUrl, agencyReportExportUrl, getLogbook, openExternalUrl,
  type AgencyReportFilters, type LogbookEntry, type LogbookPage,
} from "../api/client";
import {
  AlertBanner, AppButton, AppInput, AppSelect, Card, EmptyState, ModalDialog,
  SectionHeader, VisitStatusBadge,
} from "../components/ui";
import { id } from "../i18n/id";

const columns = [
  ["No.", 48], ["Tanggal", 105], ["Nama tamu", 170], ["Asal instansi", 160],
  ["Tujuan", 160], ["Keperluan", 160], ["Masuk", 80], ["Keluar", 80],
  ["Durasi", 100], ["Status", 220], ["Rincian", 95],
] as const;

function periodBounds(raw: string) {
  const value = raw.trim();
  if (!value) return {};
  if (!/^[1-9]\d{3}(-\d{2}(-\d{2})?)?$/.test(value)) return null;
  const [year, month = 1, day = 1] = value.split("-").map(Number);
  const from = new Date(Date.UTC(year, month - 1, day)).toISOString().slice(0, 10);
  if (!from.startsWith(value)) return null;
  const to = value.length === 4 ? value + "-12-31" : value.length === 7
    ? new Date(Date.UTC(year, month, 0)).toISOString().slice(0, 10) : from;
  return { from, to };
}

function duration(row: LogbookEntry) {
  const v = row.visit;
  if (!v.checked_in_at || (!v.checked_out_at && v.status !== "checked_in")) return "—";
  const end = v.checked_out_at ? Date.parse(v.checked_out_at) : Date.now();
  const minutes = Math.floor((end - Date.parse(v.checked_in_at)) / 60000);
  if (!Number.isFinite(minutes) || minutes < 0) return "—";
  return (minutes >= 60 ? Math.floor(minutes / 60) + " j " : "") + minutes % 60 + " m";
}

export function GuestBook(props: { departments: SelectItem[] }): JSX.Element {
  const search = signal("");
  const period = signal("");
  const department = signal<string | null>(null);
  const status = signal<string | null>(null);
  const result = signal<LogbookPage | null>(null);
  const selected = signal<LogbookEntry | null>(null);
  const busy = signal(false);
  const error = signal("");
  const statuses = Object.entries(id.visitStatuses).map(([value, title]) => ({ value, title }));
  let applied: AgencyReportFilters = {};

  async function load(page: number, filters = applied) {
    if (busy()) return;
    busy.set(true);
    error.set("");
    try {
      const response = await getLogbook(filters, page);
      applied = filters;
      result.set(response);
    } catch {
      error.set("Buku Tamu gagal dimuat. Silakan coba lagi.");
      result.set(null);
    } finally {
      busy.set(false);
    }
  }

  function apply() {
    const dates = periodBounds(period());
    if (!dates) {
      error.set("Isi periode dengan tahun, bulan, atau tanggal yang valid. Contoh 2026, 2026-12, atau 2026-12-13.");
      return;
    }
    void load(1, { ...dates, search: search().trim(), department_id: department(), status: status() });
  }

  function reset() {
    period.set("");
    search.set("");
    department.set(null);
    status.set(null);
    void load(1, {});
  }

  untracked(() => void load(1));

  const rows = () => {
    const page = result();
    if (!page) return [];
    return page.data.map((row, index) => ({
      row,
      cells: [
        String((page.page - 1) * page.size + index + 1), row.date,
        row.visit.visitor_name, row.visit.visitor_origin || "—", row.visit.department_name,
        row.visit.purpose_category, row.arrival?.slice(11) || "—", row.departure?.slice(11) || "—",
        duration(row),
      ],
    }));
  };

  return (
    <Card>
      <SectionHeader title="Buku Tamu" subtitle="Gunakan tahun, bulan, atau tanggal kunjungan. Geser tabel ke samping untuk melihat semua kolom." />
      <View class="flex-row flex-wrap items-end gap-3">
        <AppInput testID="book-search" label="Cari tamu" placeholder="Nama, kode, atau instansi" value={search()}
          onChange={(v) => search.set(v)} onSubmit={apply} class="flex-1 min-w-[200px]" />
        <AppInput testID="book-period" label="Periode" placeholder="YYYY / YYYY-MM / YYYY-MM-DD"
          value={period()} onChange={(v) => period.set(v)} onSubmit={apply} class="min-w-[220px]" />
        <AppSelect label="Unit kerja" cleanable items={props.departments} value={department()}
          placeholder="Semua unit" onChange={(v) => department.set(v)} class="flex-1 min-w-[170px]" />
        <AppSelect label="Status" cleanable items={statuses} value={status()}
          placeholder="Semua status" onChange={(v) => status.set(v)} class="flex-1 min-w-[180px]" />
        <AppButton testID="book-apply" label="Terapkan" busy={busy()} onPress={apply} />
        <AppButton label="Reset" variant="secondary" disabled={busy()} onPress={reset} />
      </View>
      <If when={Boolean(error())}><AlertBanner tone="danger" message={error()} /></If>
      <If when={!busy() && result() !== null}>
        <View class="flex-row flex-wrap items-center gap-2">
          <Text class="flex-1 min-w-[180px] text-xs text-slate-600">
            {result()?.timezone} · Durasi saat dimuat · Ekspor semua halaman hingga 10.000 kunjungan
          </Text>
          <Each of={["csv", "xlsx", "pdf"] as const}>
            {(format) => (
              <AppButton testID={`book-${format()}`} size="sm" variant="secondary"
                label={format() === "pdf" ? "Cetak / PDF" : format() === "xlsx" ? "Excel" : "CSV"}
                disabled={!result()?.data.length}
                onPress={() => void openExternalUrl(agencyReportExportUrl(format(), applied))} />
            )}
          </Each>
        </View>
        <If when={Boolean(result()?.data.length)} else={<EmptyState title="Tidak ada kunjungan untuk filter ini." />}>
          <Scroll horizontal class="w-full" contentClass="flex-col">
            <View class="flex-row bg-[#0f2d52] rounded-t-lg">
              <Each of={columns}>
                {(col) => <Text style={{ width: col()[1] }} class="px-2 py-3 text-xs font-bold text-white">{col()[0]}</Text>}
              </Each>
            </View>
            <Each of={rows()}>
              {(item) => (
                <View class="flex-row items-center border-b border-slate-200 py-2">
                  <Each of={item().cells}>
                    {(cell, i) => <Text style={{ width: columns[i()][1] }} class="px-2 text-xs text-slate-800">{cell()}</Text>}
                  </Each>
                  <View class="w-[220px] items-start px-2"><VisitStatusBadge status={item().row.visit.status} /></View>
                  <View class="w-[95px] px-2">
                    <AppButton label="Detail" size="sm" variant="secondary" testID={`book-detail-${item().row.visit.id}`}
                      onPress={() => selected.set(item().row)} />
                  </View>
                </View>
              )}
            </Each>
          </Scroll>
        </If>
        <View class="flex-row flex-wrap items-center justify-between gap-2">
          <AppButton label="Sebelumnya" variant="secondary" disabled={(result()?.page ?? 1) <= 1}
            onPress={() => void load((result()?.page ?? 1) - 1)} />
          <Text class="text-xs text-slate-700">Halaman {result()?.page}</Text>
          <AppButton testID="book-next" label="Berikutnya" disabled={!result()?.has_next}
            onPress={() => void load((result()?.page ?? 1) + 1)} />
        </View>
      </If>
      <Each of={selected() ? [selected()!] : []}>
        {(entry) => (
          <ModalDialog open title={entry().visit.visitor_name} subtitle={entry().visit.visit_code} onClose={() => selected.set(null)}>
            <View class="gap-3">
              <VisitStatusBadge status={entry().visit.status} />
              <Text>{entry().visit.visitor_origin || "—"} · {entry().visit.visitor_phone_masked || "—"} · {entry().visit.id_doc_number_masked || "—"}</Text>
              <Text>Tujuan: {entry().visit.department_name} · {entry().visit.host_name || "—"} · {entry().visit.location_name || "—"}</Text>
              <Text>Keperluan: {entry().visit.purpose_category} · {entry().visit.purpose_detail || "—"}</Text>
              <Text>{id.visitKinds[entry().visit.visit_kind]} · {entry().date} · {entry().schedule}</Text>
              <Text>Masuk: {entry().arrival || "—"} · Keluar: {entry().departure || "—"} · Durasi: {duration(entry())}</Text>
              <Text>Jumlah tamu: {entry().visit.actual_guest_count ?? "—"} dari {entry().visit.planned_guest_count} · Kartu: {entry().visit.visitor_badge_number || "—"}</Text>
              <If when={entry().visit.has_photo}>
                <AppButton label="Lihat foto tamu" onPress={() => void openExternalUrl(agencyAttachmentUrl(entry().visit.id, "photo"))} />
              </If>
              <If when={entry().visit.has_letter}>
                <AppButton label="Lihat surat tugas" onPress={() => void openExternalUrl(agencyAttachmentUrl(entry().visit.id, "letter"))} />
              </If>
              <AppButton testID="book-close" label="Tutup" variant="secondary" onPress={() => selected.set(null)} />
            </View>
          </ModalDialog>
        )}
      </Each>
    </Card>
  );
}
