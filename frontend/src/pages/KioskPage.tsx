import { cleanup, effect, untracked, signal, Text, View, type JSX } from "nsh";
import { Button, type SelectItem } from "nsh/base";

import {
  ApiError,
  getKioskSession,
  getPublicAgencyDetail,
  listPublicAgencies,
  lockKiosk,
  scanKioskVisit,
  submitKioskWalkIn,
  unlockKiosk,
} from "../api/client";
import type {
  KioskSessionResponse,
  PublicAgencySummary,
  PublicLocationItem,
  PublicVisitView,
} from "../api/types";
import {
  AlertBanner,
  AppButton,
  AppCheckbox,
  AppInput,
  AppSelect,
  Badge,
  Card,
  SectionHeader,
  VisitStatusBadge,
} from "../components/ui";
import { id } from "../i18n/id";
import {
  formatFileSize,
  parseQrVisitInput,
  pickVisitorPhotoFile,
  type PickedUploadResult,
} from "../platform/scanner";
import { isNativePlatform } from "../platform/serverConfig";
import { openServerSettingsModal } from "../components/ServerSettingsModal";

type KioskScreen = "menu" | "walk_in" | "scan" | "confirmation";

export function KioskPage(props: { onLockedChange: (locked: boolean) => void }): JSX.Element {
  const session = signal<KioskSessionResponse | null>(null);
  const checkingSession = signal(true);
  const screen = signal<KioskScreen>("menu");

  effect(() => {
    props.onLockedChange(!checkingSession() && !session());
  });
  cleanup(() => props.onLockedChange(false));

  // Unlock screen state
  const agencies = signal<PublicAgencySummary[]>([]);
  const selectedSlug = signal<string | null>(null);
  const locations = signal<PublicLocationItem[]>([]);
  const selectedLocationId = signal<string | null>(null);
  const pinInput = signal("");
  const unlockBusy = signal(false);
  const unlockError = signal<string | null>(null);

  // Scan screen state
  const scanCodeInput = signal("");
  const scanActualGuests = signal("");
  const scanAction = signal<"auto" | "check_in" | "check_out">("auto");
  const scanBusy = signal(false);
  const scanError = signal<string | null>(null);

  // Walk-in form state
  const walkInDeptId = signal<string | null>(null);
  const walkInHostId = signal<string | null>(null);
  const walkInPartyType = signal<"individual" | "group">("individual");
  const walkInName = signal("");
  const walkInOrigin = signal("");
  const walkInPhone = signal("");
  const walkInDocType = signal<string | null>("ktp");
  const walkInDocNumber = signal("");
  const walkInCount = signal("2");
  const walkInPurpose = signal<string | null>("Konsultasi Layanan");
  const walkInConsent = signal(false);
  const walkInPhoto = signal<PickedUploadResult | null>(null);
  const walkInBusy = signal(false);
  const walkInError = signal<string | null>(null);

  // Confirmation screen + auto-reset countdown
  const confirmationVisit = signal<PublicVisitView | null>(null);
  const confirmationLabel = signal("");
  const countdownSec = signal(10);
  let resetTimer: ReturnType<typeof setInterval> | null = null;

  function stopAutoResetTimer(): void {
    if (resetTimer !== null) {
      clearInterval(resetTimer);
      resetTimer = null;
    }
  }

  function resetFormsAndGoMenu(): void {
    stopAutoResetTimer();
    scanCodeInput.set("");
    scanActualGuests.set("");
    scanAction.set("auto");
    scanError.set(null);
    walkInName.set("");
    walkInOrigin.set("");
    walkInPhone.set("");
    walkInDocNumber.set("");
    walkInCount.set("2");
    walkInConsent.set(false);
    walkInPhoto.set(null);
    walkInError.set(null);
    confirmationVisit.set(null);
    screen.set("menu");
  }

  function startConfirmation(visit: PublicVisitView, label: string): void {
    stopAutoResetTimer();
    confirmationVisit.set(visit);
    confirmationLabel.set(label);
    countdownSec.set(10);
    screen.set("confirmation");
    resetTimer = setInterval(() => {
      const next = countdownSec() - 1;
      if (next <= 0) {
        resetFormsAndGoMenu();
      } else {
        countdownSec.set(next);
      }
    }, 1000);
  }

  cleanup(stopAutoResetTimer);

  async function initKiosk(): Promise<void> {
    checkingSession.set(true);
    try {
      const active = await getKioskSession();
      session.set(active);
      if (active.departments.length === 1 && active.departments[0]) {
        walkInDeptId.set(active.departments[0].id);
      }
    } catch {
      session.set(null);
      try {
        const agList = await listPublicAgencies();
        agencies.set(agList);
        if (agList.length === 1 && agList[0]) {
          selectedSlug.set(agList[0].slug);
          await loadAgencyLocations(agList[0].slug);
        }
      } catch (err) {
        unlockError.set(
          err instanceof Error ? err.message : "Gagal memuat daftar OPD.",
        );
      }
    } finally {
      checkingSession.set(false);
    }
  }

  async function loadAgencyLocations(slug: string): Promise<void> {
    selectedSlug.set(slug);
    selectedLocationId.set(null);
    locations.set([]);
    try {
      const detail = await getPublicAgencyDetail(slug);
      locations.set(detail.locations);
      if (detail.locations.length === 1 && detail.locations[0]) {
        selectedLocationId.set(detail.locations[0].id);
      }
    } catch (err) {
      unlockError.set(
        err instanceof Error ? err.message : "Gagal memuat Lokasi OPD.",
      );
    }
  }

  untracked(() => {
    void initKiosk();
  });

  async function handleUnlock(): Promise<void> {
    unlockError.set(null);
    const locId = selectedLocationId();
    const pin = pinInput().trim();
    if (!locId) {
      unlockError.set("Pilih Lokasi perangkat Kiosk terlebih dahulu.");
      return;
    }
    if (!pin) {
      unlockError.set("Masukkan PIN Lokasi Kiosk.");
      return;
    }
    unlockBusy.set(true);
    try {
      const active = await unlockKiosk(locId, pin);
      session.set(active);
      pinInput.set("");
      if (active.departments.length === 1 && active.departments[0]) {
        walkInDeptId.set(active.departments[0].id);
      }
      resetFormsAndGoMenu();
    } catch (err) {
      unlockError.set(
        err instanceof ApiError
          ? err.firstError()
          : "PIN Lokasi tidak valid.",
      );
    } finally {
      unlockBusy.set(false);
    }
  }

  async function handleLock(): Promise<void> {
    stopAutoResetTimer();
    try {
      await lockKiosk();
    } catch {
      // Ignore error on lock cleanup.
    } finally {
      session.set(null);
      await initKiosk();
    }
  }

  async function handleScanSubmit(): Promise<void> {
    scanError.set(null);
    const parsed = parseQrVisitInput(scanCodeInput());
    if (!parsed.visitCode) {
      scanError.set("Pindai QR atau ketik Kode Kunjungan yang valid.");
      return;
    }
    const count = Number.parseInt(scanActualGuests(), 10);
    scanBusy.set(true);
    try {
      const res = await scanKioskVisit({
        code: parsed.visitCode,
        actual_guest_count: Number.isFinite(count) && count > 0 ? count : null,
        action: scanAction(),
      });
      startConfirmation(
        res.visit,
        res.action === "checked_in"
          ? "Check-in Berhasil — Silakan Masuk"
          : "Check-out Berhasil — Terima Kasih atas Kunjungan Anda",
      );
    } catch (err) {
      scanError.set(
        err instanceof ApiError
          ? err.firstError()
          : "Kode Kunjungan tidak ditemukan atau tidak valid untuk Kiosk ini.",
      );
    } finally {
      scanBusy.set(false);
    }
  }

  async function handleWalkInSubmit(): Promise<void> {
    walkInError.set(null);
    if (!walkInDeptId()) {
      walkInError.set("Pilih Unit Kerja tujuan terlebih dahulu.");
      return;
    }
    if (!walkInName().trim()) {
      walkInError.set("Nama Tamu wajib diisi.");
      return;
    }
    if (!walkInConsent()) {
      walkInError.set("Centang persetujuan privasi UU PDP untuk melanjutkan.");
      return;
    }
    const count = Number.parseInt(walkInCount(), 10);
    walkInBusy.set(true);
    try {
      const res = await submitKioskWalkIn({
        department_id: walkInDeptId()!,
        host_user_id: walkInHostId(),
        party_type: walkInPartyType(),
        visitor_name: walkInName().trim(),
        visitor_origin: walkInOrigin().trim() || null,
        visitor_phone: walkInPhone().trim() || null,
        id_doc_type: walkInDocNumber().trim() ? walkInDocType() : null,
        id_doc_number: walkInDocNumber().trim() || null,
        planned_guest_count:
          walkInPartyType() === "group" && Number.isFinite(count) && count > 0
            ? count
            : 1,
        purpose_category: walkInPurpose() || "Informasi",
        privacy_consent_accepted: walkInConsent(),
        photoFile: walkInPhoto()?.file ?? null,
      });
      startConfirmation(
        res.visit,
        "Pendaftaran Tamu Langsung & Check-in Berhasil",
      );
    } catch (err) {
      walkInError.set(
        err instanceof ApiError
          ? err.firstError()
          : "Gagal mendaftarkan Tamu Langsung.",
      );
    } finally {
      walkInBusy.set(false);
    }
  }

  const agencyItems = (): SelectItem[] =>
    agencies().map((a) => ({ value: a.slug, title: `${a.short_name} — ${a.name}` }));

  const locationItems = (): SelectItem[] =>
    locations().map((l) => ({
      value: l.id,
      title: l.address ? `${l.name} (${l.address})` : l.name,
    }));

  const deptItems = (): SelectItem[] =>
    (session()?.departments ?? []).map((d) => ({
      value: d.id,
      title: `${d.code} — ${d.name}`,
    }));

  const hostItems = (): SelectItem[] =>
    (session()?.hosts ?? []).map((h) => ({
      value: h.id,
      title: h.job_title ? `${h.full_name} (${h.job_title})` : h.full_name,
    }));

  return (
    <View class="gap-5">
      <If when={checkingSession()}>
        <Card>
          <Text class="text-sm text-slate-600">{id.common.loading}</Text>
        </Card>
      </If>

      {/* LOCKED STATE: PIN UNLOCK SCREEN */}
      <If when={!checkingSession() && !session()}>
        <Card class="max-w-[640px] w-full self-center">
          <View class="flex-row flex-wrap items-center justify-between gap-2">
            <Badge label={id.kiosk.lockedBadge} tone="warning" />
            <View class="flex-row items-center gap-2">
              <If when={isNativePlatform()}>
                <AppButton
                  testID="kiosk-server-settings-btn"
                  label="Pengaturan Server"
                  size="sm"
                  variant="ghost"
                  onPress={openServerSettingsModal}
                />
              </If>
              <Text class="text-xs font-semibold text-slate-500">
                {id.kiosk.title}
              </Text>
            </View>
          </View>
          <SectionHeader
            title={id.kiosk.unlockHeading}
            subtitle={id.kiosk.unlockHint}
          />
          <If when={Boolean(unlockError())}>
            <AlertBanner tone="danger" message={unlockError() ?? ""} />
          </If>
          <AppSelect
            testID="kiosk-agency-select"
            label={`Pilih ${id.glossary.agency}`}
            required
            searchable
            items={agencyItems()}
            value={selectedSlug()}
            placeholder="Pilih OPD Pemilik Perangkat"
            onChange={(slug) => {
              if (slug) void loadAgencyLocations(slug);
            }}
          />
          <AppSelect
            testID="kiosk-location-select"
            label={`Pilih ${id.glossary.location} Kiosk`}
            required
            items={locationItems()}
            value={selectedLocationId()}
            placeholder="Pilih Lokasi Lobi / Pos"
            onChange={(loc) => selectedLocationId.set(loc)}
          />
          <AppInput
            testID="kiosk-pin-input"
            label="PIN Lokasi Kiosk (4–12 Karakter)"
            required
            masked
            value={pinInput()}
            placeholder="Masukkan PIN Kiosk"
            onChange={(v) => pinInput.set(v)}
            onSubmit={() => void handleUnlock()}
          />
          <AppButton
            testID="kiosk-unlock-btn"
            label={id.kiosk.unlockSubmit}
            size="kiosk"
            busy={unlockBusy()}
            onPress={() => void handleUnlock()}
          />
        </Card>
      </If>

      {/* UNLOCKED STATE */}
      <If when={!checkingSession() && Boolean(session())}>
        {/* Kiosk Top Bar */}
        <Card class="bg-[#0f2d52] border-[#1e3a5f]">
          <View class="flex-row flex-wrap items-center justify-between gap-3">
            <View class="gap-1">
              <Badge label={id.kiosk.unlockedBadge} tone="success" />
              <Text class="text-xl font-bold text-white">
                {session()?.agency.name}
              </Text>
              <Text class="text-sm text-sky-200">
                {id.glossary.location}: {session()?.location.name}
                {session()?.location.address
                  ? ` — ${session()?.location.address}`
                  : ""}
              </Text>
            </View>
            <AppButton
              testID="kiosk-lock-btn"
              label={id.kiosk.lockButton}
              variant="secondary"
              size="sm"
              onPress={() => void handleLock()}
            />
          </View>
        </Card>

        {/* MENU HOME */}
        <If when={screen() === "menu"}>
          <Card>
            <SectionHeader
              title={id.kiosk.menuHeading}
              subtitle="Sentuh salah satu layanan di bawah ini."
            />
            <View class="flex-row flex-wrap gap-4">
              <Button
                testID="kiosk-open-walkin-btn"
                onPress={() => screen.set("walk_in")}
                class="flex-1 min-w-[260px] min-h-[150px] rounded-2xl bg-[#0f2d52] border-2 border-[#1d4ed8] p-6 justify-center gap-2 hover:bg-[#163b6b]"
              >
                <Text class="text-xl font-bold text-white">
                  {id.kiosk.walkInTileTitle}
                </Text>
                <Text class="text-sm text-sky-100">
                  {id.kiosk.walkInTileDesc}
                </Text>
              </Button>

              <Button
                testID="kiosk-open-scan-btn"
                onPress={() => screen.set("scan")}
                class="flex-1 min-w-[260px] min-h-[150px] rounded-2xl bg-emerald-700 border-2 border-emerald-500 p-6 justify-center gap-2 hover:bg-emerald-800"
              >
                <Text class="text-xl font-bold text-white">
                  {id.kiosk.scanTileTitle}
                </Text>
                <Text class="text-sm text-emerald-100">
                  {id.kiosk.scanTileDesc}
                </Text>
              </Button>
            </View>
          </Card>
        </If>

        {/* WALK-IN TOUCH FORM */}
        <If when={screen() === "walk_in"}>
          <Card>
            <SectionHeader
              title={id.kiosk.walkInTileTitle}
              right={
                <AppButton
                  label="← Kembali ke Menu"
                  variant="secondary"
                  size="sm"
                  onPress={resetFormsAndGoMenu}
                />
              }
            />
            <If when={Boolean(walkInError())}>
              <AlertBanner tone="danger" message={walkInError() ?? ""} />
            </If>
            <View class="flex-row flex-wrap gap-4">
              <AppSelect
                testID="kiosk-walkin-dept"
                label={id.glossary.department}
                required
                items={deptItems()}
                value={walkInDeptId()}
                placeholder="Pilih Unit Kerja Tujuan"
                onChange={(v) => walkInDeptId.set(v)}
                class="flex-1 min-w-[240px]"
              />
              <AppSelect
                testID="kiosk-walkin-host"
                label={`${id.glossary.host} (${id.common.optionalField})`}
                cleanable
                items={hostItems()}
                value={walkInHostId()}
                placeholder="Pilih Tuan Rumah"
                onChange={(v) => walkInHostId.set(v)}
                class="flex-1 min-w-[240px]"
              />
            </View>
            <View class="flex-row flex-wrap gap-3">
              <AppButton
                label="Individu"
                size="kiosk"
                variant={walkInPartyType() === "individual" ? "primary" : "secondary"}
                onPress={() => walkInPartyType.set("individual")}
              />
              <AppButton
                label="Rombongan"
                size="kiosk"
                variant={walkInPartyType() === "group" ? "primary" : "secondary"}
                onPress={() => walkInPartyType.set("group")}
              />
            </View>
            <View class="flex-row flex-wrap gap-4">
              <AppInput
                testID="kiosk-walkin-name"
                label="Nama Lengkap Tamu"
                required
                value={walkInName()}
                placeholder="Masukkan nama Anda"
                onChange={(v) => walkInName.set(v)}
                class="flex-1 min-w-[240px]"
              />
              <AppInput
                testID="kiosk-walkin-origin"
                label="Asal Instansi / Alamat"
                value={walkInOrigin()}
                placeholder="Instansi atau asal domisili"
                onChange={(v) => walkInOrigin.set(v)}
                class="flex-1 min-w-[240px]"
              />
            </View>
            <View class="flex-row flex-wrap gap-4">
              <AppInput
                testID="kiosk-walkin-phone"
                label="Nomor Telepon"
                keyboardType="phone-pad"
                value={walkInPhone()}
                onChange={(v) => walkInPhone.set(v)}
                class="flex-1 min-w-[200px]"
              />
              <AppInput
                testID="kiosk-walkin-doc-number"
                label="Nomor Identitas (Opsional)"
                value={walkInDocNumber()}
                onChange={(v) => walkInDocNumber.set(v)}
                class="flex-1 min-w-[200px]"
              />
              <If when={walkInPartyType() === "group"}>
                <AppInput
                  label="Jumlah Tamu Hadir"
                  keyboardType="numeric"
                  value={walkInCount()}
                  onChange={(v) => walkInCount.set(v)}
                  class="w-[160px]"
                />
              </If>
            </View>
            <AppSelect
              label="Keperluan Kunjungan"
              required
              items={id.purposeCategories.map((c) => ({ value: c, title: c }))}
              value={walkInPurpose()}
              onChange={(v) => walkInPurpose.set(v)}
            />
            <View class="flex-row flex-wrap items-center gap-3">
              <AppButton
                label="Ambil / Unggah Foto Diri (Opsional)"
                variant="secondary"
                size="kiosk"
                onPress={async () => {
                  try {
                    const p = await pickVisitorPhotoFile();
                    if (p) walkInPhoto.set(p);
                  } catch (err) {
                    walkInError.set(
                      err instanceof Error ? err.message : "Gagal memilih foto.",
                    );
                  }
                }}
              />
              <If when={Boolean(walkInPhoto())}>
                <Text class="text-xs font-semibold text-emerald-700">
                  Foto: {walkInPhoto()?.name} (
                  {formatFileSize(walkInPhoto()?.size ?? 0)})
                </Text>
              </If>
            </View>
            <AppCheckbox
              testID="kiosk-walkin-consent"
              checked={walkInConsent()}
              label={id.visitForm.consentText}
              onChange={(checked) => walkInConsent.set(checked)}
            />
            <AppButton
              testID="kiosk-walkin-submit"
              label={id.kiosk.walkInSubmit}
              size="kiosk"
              variant="success"
              busy={walkInBusy()}
              onPress={() => void handleWalkInSubmit()}
            />
          </Card>
        </If>

        {/* QR / CODE SCAN SCREEN */}
        <If when={screen() === "scan"}>
          <Card>
            <SectionHeader
              title={id.kiosk.scanTileTitle}
              right={
                <AppButton
                  label="← Kembali ke Menu"
                  variant="secondary"
                  size="sm"
                  onPress={resetFormsAndGoMenu}
                />
              }
            />
            <If when={Boolean(scanError())}>
              <AlertBanner tone="danger" message={scanError() ?? ""} />
            </If>
            <AppInput
              testID="kiosk-scan-code-input"
              label="Pindai QR Tiket atau Masukkan Kode Kunjungan"
              autoFocus
              required
              value={scanCodeInput()}
              placeholder="VST-20261214-000001"
              onChange={(v) => scanCodeInput.set(v)}
              onSubmit={() => void handleScanSubmit()}
            />
            <View class="flex-row flex-wrap gap-3">
              <AppInput
                label="Jumlah Hadir Rombongan (Opsional)"
                keyboardType="numeric"
                value={scanActualGuests()}
                placeholder="Isi jika Rombongan"
                onChange={(v) => scanActualGuests.set(v)}
                class="flex-1 min-w-[220px]"
              />
              <AppSelect
                label="Mode Tindakan"
                items={[
                  { value: "auto", title: "Otomatis (Check-in / Check-out)" },
                  { value: "check_in", title: "Check-in Masuk" },
                  { value: "check_out", title: "Check-out Pulang" },
                ]}
                value={scanAction()}
                onChange={(val) =>
                  scanAction.set(
                    val === "check_in" || val === "check_out" ? val : "auto",
                  )
                }
                class="flex-1 min-w-[220px]"
              />
            </View>
            <AppButton
              testID="kiosk-scan-submit"
              label={id.kiosk.scanSubmit}
              size="kiosk"
              variant="success"
              busy={scanBusy()}
              onPress={() => void handleScanSubmit()}
            />
          </Card>
        </If>

        {/* CONFIRMATION + AUTO-RESET SCREEN */}
        <If when={screen() === "confirmation" && Boolean(confirmationVisit())}>
          <Card class="border-emerald-400 bg-emerald-50/60 items-center py-8 gap-4">
            <Badge label={id.kiosk.confirmationTitle} tone="success" />
            <Text class="text-2xl font-bold text-emerald-950 text-center">
              {confirmationLabel()}
            </Text>
            <View class="rounded-xl bg-white border border-emerald-200 p-5 w-full max-w-[460px] gap-2">
              <Text class="text-xs text-slate-500">Kode Kunjungan</Text>
              <Text class="text-xl font-bold text-[#0f2d52]">
                {confirmationVisit()?.visit_code}
              </Text>
              <Text class="text-sm font-semibold text-slate-900">
                Tamu: {confirmationVisit()?.visitor_name}
              </Text>
              <VisitStatusBadge
                status={confirmationVisit()?.status ?? "checked_in"}
              />
            </View>
            <Text class="text-sm font-semibold text-slate-700">
              {id.kiosk.autoResetNotice} {countdownSec()} detik...
            </Text>
            <AppButton
              testID="kiosk-back-menu-now"
              label={id.kiosk.backNowButton}
              size="kiosk"
              onPress={resetFormsAndGoMenu}
            />
          </Card>
        </If>
      </If>
    </View>
  );
}
