import { Image, untracked, signal, Text, View, type JSX } from "nsh";

import { agencyLogoUrl, listPublicAgencies } from "../api/client";
import type { PublicAgencySummary } from "../api/types";
import {
  AlertBanner,
  AppButton,
  AppInput,
  Badge,
  Card,
  EmptyState,
  SectionHeader,
} from "../components/ui";
import { id } from "../i18n/id";
import { summarizeOperatingHours } from "../platform/format";
import { parseQrVisitInput } from "../platform/scanner";
import { navigateTo } from "../router";

export function PublicDirectoryPage(): JSX.Element {
  const searchQuery = signal("");
  const agencies = signal<PublicAgencySummary[]>([]);
  const loading = signal(true);
  const error = signal<string | null>(null);

  const trackCode = signal("");
  const trackToken = signal("");
  const trackError = signal<string | null>(null);

  async function fetchAgencies(q?: string): Promise<void> {
    loading.set(true);
    error.set(null);
    try {
      const list = await listPublicAgencies(q);
      agencies.set(list);
    } catch (err) {
      error.set(
        err instanceof Error
          ? err.message
          : "Gagal memuat daftar OPD. Pastikan koneksi ke backend API tersedia.",
      );
    } finally {
      loading.set(false);
    }
  }

  untracked(() => {
    void fetchAgencies();
  });

  function handleQuickTrack(): void {
    trackError.set(null);
    const parsed = parseQrVisitInput(trackCode());
    const token = parsed.trackingToken || trackToken().trim();
    if (!parsed.visitCode) {
      trackError.set("Masukkan Kode Kunjungan atau tempel tautan pelacakan.");
      return;
    }
    navigateTo({
      name: "track",
      code: parsed.visitCode,
      token,
    });
  }

  return (
    <View class="gap-5">
      {/* Formal Government Hero */}
      <View class="rounded-2xl bg-[#0f2d52] border border-[#1e3a5f] p-6 gap-3">
        <Badge label={id.app.parentPortal} tone="info" />
        <Text class="text-2xl font-bold text-white">
          {id.publicPortal.heroTitle}
        </Text>
        <Text class="text-sm leading-6 text-sky-100 max-w-[780px]">
          {id.publicPortal.heroDescription}
        </Text>
      </View>

      {/* Quick Track Bar */}
      <Card>
        <SectionHeader
          title={id.publicPortal.trackBarTitle}
          subtitle="Masukkan Kode Kunjungan dan Token Pelacakan dari bukti pengajuan atau email notifikasi."
        />
        <If when={Boolean(trackError())}>
          <AlertBanner tone="danger" message={trackError() ?? ""} />
        </If>
        <View class="flex-row flex-wrap items-end gap-3">
          <AppInput
            label="Kode Kunjungan atau Tautan"
            testID="home-track-code"
            placeholder={id.publicPortal.trackCodePlaceholder}
            value={trackCode()}
            onChange={(val) => {
              trackCode.set(val);
              const parsed = parseQrVisitInput(val);
              if (parsed.trackingToken && !trackToken()) {
                trackToken.set(parsed.trackingToken);
              }
            }}
            onSubmit={handleQuickTrack}
            class="flex-1 min-w-[230px]"
          />
          <AppInput
            label="Token Pelacakan"
            testID="home-track-token"
            placeholder={id.publicPortal.trackTokenPlaceholder}
            value={trackToken()}
            onChange={(val) => trackToken.set(val)}
            onSubmit={handleQuickTrack}
            class="flex-1 min-w-[230px]"
          />
          <AppButton
            testID="home-track-submit"
            label={id.publicPortal.trackSubmit}
            variant="success"
            onPress={handleQuickTrack}
          />
        </View>
      </Card>

      {/* OPD Directory Search & Cards */}
      <Card>
        <SectionHeader
          title="Direktori Instansi / OPD Layanan Tamu"
          subtitle="Pilih OPD tujuan untuk mengajukan permohonan Kunjungan Individu maupun Rombongan."
          right={
            <AppButton
              testID="home-refresh-agencies"
              label={id.common.refresh}
              variant="secondary"
              size="sm"
              onPress={() => void fetchAgencies(searchQuery())}
            />
          }
        />

        <View class="flex-row flex-wrap items-end gap-3">
          <AppInput
            testID="home-agency-search"
            placeholder={id.publicPortal.searchPlaceholder}
            value={searchQuery()}
            onChange={(val) => searchQuery.set(val)}
            onSubmit={() => void fetchAgencies(searchQuery())}
            class="flex-1 min-w-[240px]"
          />
          <AppButton
            testID="home-agency-search-btn"
            label={id.common.search}
            onPress={() => void fetchAgencies(searchQuery())}
          />
          <If when={searchQuery().trim().length > 0}>
            <AppButton
              label={id.common.reset}
              variant="secondary"
              onPress={() => {
                searchQuery.set("");
                void fetchAgencies();
              }}
            />
          </If>
        </View>

        <If when={Boolean(error())}>
          <AlertBanner tone="danger" title="Kendala Memuat Direktori" message={error() ?? ""} />
        </If>

        <If when={loading()}>
          <Text class="text-sm text-slate-500 py-4">{id.common.loading}</Text>
        </If>

        <If when={!loading() && agencies().length === 0}>
          <EmptyState
            title={id.publicPortal.noAgenciesMatch}
            description="Periksa kembali ejaan nama atau singkatan OPD, atau klik Muat Ulang."
          />
        </If>

        <View class="flex-row flex-wrap gap-4">
          <Each of={agencies()}>
            {(agency) => {
              const hours = () => summarizeOperatingHours(agency().operating_hours_json);
              return (
                <View class="flex-1 min-w-[290px] max-w-[420px] rounded-xl border border-slate-300 bg-slate-50/70 p-4 justify-between gap-4">
                  <View class="gap-3">
                    <View class="flex-row items-center gap-3">
                      <If
                        when={Boolean(agency().logo_object_key)}
                        else={
                          <View class="w-12 h-12 rounded-xl bg-[#0f2d52] items-center justify-center">
                            <Text class="text-sm font-bold text-white">
                              {agency().short_name.slice(0, 4)}
                            </Text>
                          </View>
                        }
                      >
                        <Image
                          src={agencyLogoUrl(agency().slug)}
                          accessibilityLabel={`Logo ${agency().name}`}
                          class="w-12 h-12 rounded-xl bg-white border border-slate-200"
                        />
                      </If>
                      <View class="flex-1 gap-0.5">
                        <Text class="text-xs font-bold uppercase text-sky-800">
                          {agency().short_name}
                        </Text>
                        <Text class="text-base font-bold text-slate-900">
                          {agency().name}
                        </Text>
                      </View>
                    </View>

                    <View class="flex-row flex-wrap gap-1.5">
                      <Badge
                        label={
                          agency().require_letter_for_group
                            ? id.publicPortal.groupLetterBadgeRequired
                            : "Rombongan Tanpa Wajib Surat"
                        }
                        tone={agency().require_letter_for_group ? "warning" : "neutral"}
                      />
                      <If when={agency().use_visitor_badge}>
                        <Badge label={id.publicPortal.badgePolicyOn} tone="info" />
                      </If>
                    </View>

                    <View class="rounded-lg bg-white border border-slate-200 p-2.5 gap-1">
                      <Text class="text-[11px] font-semibold text-slate-600">
                        {id.publicPortal.operatingHoursTitle}
                      </Text>
                      <Text class="text-xs text-slate-700">
                        {hours()[0] ?? "Senin – Jumat: 08:00 – 16:00"}
                      </Text>
                    </View>
                  </View>

                  <AppButton
                    testID={`select-agency-${agency().slug}`}
                    label={id.publicPortal.selectAgencyAction}
                    onPress={() =>
                      navigateTo({ name: "agency", slug: agency().slug })
                    }
                  />
                </View>
              );
            }}
          </Each>
        </View>
      </Card>
    </View>
  );
}
