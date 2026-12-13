import { Clipboard, effect, Image, signal, Text, untracked, View, type JSX } from "nsh";
import type { SelectItem } from "nsh/base";

import {
  agencyLogoUrl,
  ApiError,
  consumePublicSsoAutofill,
  getPublicAgencyDetail,
  getSsoProviders,
  navigateToSsoRedirect,
  ssoBanjarmasinPintarUrl,
  submitPublicVisit,
} from "../api/client";
import type {
  PublicAgencyDetailResponse,
  PublicVisitCreatedResponse,
  SsoProviderStatus,
  VisitMemberInput,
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
} from "../components/ui";
import { id } from "../i18n/id";
import {
  buildRfc3339,
  summarizeOperatingHours,
  todayIsoDate,
} from "../platform/format";
import {
  formatFileSize,
  pickVisitLetterFile,
  pickVisitorPhotoFile,
  type PickedUploadResult,
} from "../platform/scanner";
import { currentRoute, navigateTo, routeToUrlPath } from "../router";

export function AgencyVisitFormPage(props: { slug: string }): JSX.Element {
  const detail = signal<PublicAgencyDetailResponse | null>(null);
  const loading = signal(true);
  const loadError = signal<string | null>(null);

  // Form fields
  const departmentId = signal<string | null>(null);
  const locationId = signal<string | null>(null);
  const meetingRoomId = signal<string | null>(null);
  const hostUserId = signal<string | null>(null);
  const partyType = signal<"individual" | "group">("individual");
  const visitorName = signal("");
  const visitorOrigin = signal("");
  const visitorPhone = signal("");
  const visitorEmail = signal("");
  const idDocType = signal<string | null>("ktp");
  const idDocNumber = signal("");
  const plannedGuestCount = signal("2");
  const members = signal<VisitMemberInput[]>([
    { full_name: "", title_or_role: "" },
  ]);

  const visitDate = signal(todayIsoDate());
  const startTime = signal("09:00");
  const endTime = signal("10:00");
  const purposeCategory = signal<string | null>("Koordinasi");
  const purposeDetail = signal("");

  const letterFile = signal<PickedUploadResult | null>(null);
  const photoFile = signal<PickedUploadResult | null>(null);
  const consentAccepted = signal(false);

  const submitting = signal(false);
  const formError = signal<string | null>(null);
  const fieldErrors = signal<Record<string, string[]>>({});
  const createdResult = signal<PublicVisitCreatedResponse | null>(null);
  const copyFeedback = signal<string | null>(null);
  const ssoProvider = signal<SsoProviderStatus | null>(null);
  const ssoAutofillBusy = signal(false);
  const ssoAutofillNotice = signal<string | null>(null);
  const consumedTicket = signal<string | null>(null);

  untracked(() => {
    void getSsoProviders()
      .then((res) => {
        ssoProvider.set(res.banjarmasin_pintar);
      })
      .catch(() => null);
  });

  effect(() => {
    const route = currentRoute();
    if (route.name !== "agency" || route.slug !== props.slug) {
      return;
    }
    if (route.ssoError) {
      formError.set(
        id.auth.ssoErrors[route.ssoError] ??
          "Gagal mengambil data profil dari SSO Banjarmasin Pintar.",
      );
      untracked(() => navigateTo({ name: "agency", slug: props.slug }, "replace"));
      return;
    }
    if (route.ssoAutofill && route.ssoAutofill !== consumedTicket()) {
      const ticket = route.ssoAutofill;
      untracked(() => {
        consumedTicket.set(ticket);
        ssoAutofillBusy.set(true);
        void consumePublicSsoAutofill(ticket)
          .then((profile) => {
            if (profile.visitor_name) visitorName.set(profile.visitor_name);
            if (profile.visitor_email) visitorEmail.set(profile.visitor_email);
            if (profile.visitor_phone) visitorPhone.set(profile.visitor_phone);
            if (profile.visitor_origin) visitorOrigin.set(profile.visitor_origin);
            if (profile.id_doc_type) idDocType.set(profile.id_doc_type);
            if (profile.id_doc_number) idDocNumber.set(profile.id_doc_number);
            ssoAutofillNotice.set(
              "Data profil Banjarmasin Pintar berhasil diisikan otomatis. Silakan periksa kembali dan centang persetujuan UU PDP.",
            );
          })
          .catch((err) => {
            formError.set(
              err instanceof ApiError
                ? err.firstError()
                : "Tiket isi otomatis SSO tidak valid atau sudah kedaluwarsa.",
            );
          })
          .finally(() => {
            ssoAutofillBusy.set(false);
            navigateTo({ name: "agency", slug: props.slug }, "replace");
          });
      });
    }
  });

  async function loadAgency(slug: string): Promise<void> {
    loading.set(true);
    loadError.set(null);
    createdResult.set(null);
    try {
      const data = await getPublicAgencyDetail(slug);
      detail.set(data);
      if (data.departments.length === 1 && data.departments[0]) {
        departmentId.set(data.departments[0].id);
      }
      if (data.locations.length === 1 && data.locations[0]) {
        locationId.set(data.locations[0].id);
      }
    } catch (err) {
      loadError.set(
        err instanceof Error ? err.message : "OPD tidak ditemukan atau tidak aktif.",
      );
    } finally {
      loading.set(false);
    }
  }

  effect(() => {
    const slug = props.slug;
    untracked(() => {
      void loadAgency(slug);
    });
  });

  const departmentItems = (): SelectItem[] =>
    (detail()?.departments ?? []).map((d) => ({
      value: d.id,
      title: `${d.code} — ${d.name}`,
    }));

  const locationItems = (): SelectItem[] =>
    (detail()?.locations ?? []).map((l) => ({
      value: l.id,
      title: l.address ? `${l.name} (${l.address})` : l.name,
    }));

  const meetingRoomItems = (): SelectItem[] => {
    const selectedLoc = locationId();
    const allRooms = detail()?.meeting_rooms ?? [];
    const filtered = selectedLoc
      ? allRooms.filter((r) => r.location_id === selectedLoc)
      : allRooms;
    return filtered.map((r) => ({
      value: r.id,
      title: `${r.name} (${r.code}, kap. ${r.capacity}${r.floor_label ? `, ${r.floor_label}` : ""})`,
    }));
  };

  const selectedMeetingRoom = () =>
    (detail()?.meeting_rooms ?? []).find((r) => r.id === meetingRoomId()) ?? null;

  const hostItems = (): SelectItem[] => {
    const selectedDept = departmentId();
    const allHosts = detail()?.hosts ?? [];
    const filtered = selectedDept
      ? allHosts.filter((h) => !h.department_id || h.department_id === selectedDept)
      : allHosts;
    return filtered.map((h) => ({
      value: h.id,
      title: h.job_title ? `${h.full_name} — ${h.job_title}` : h.full_name,
    }));
  };

  const docTypeItems: SelectItem[] = [
    { value: "ktp", title: "KTP" },
    { value: "sim", title: "SIM" },
    { value: "paspor", title: "Paspor" },
    { value: "kartu_pegawai", title: "Kartu Pegawai" },
    { value: "lainnya", title: "Identitas Lainnya" },
  ];

  const purposeItems: SelectItem[] = id.purposeCategories.map((c) => ({
    value: c,
    title: c,
  }));

  function fieldErr(name: string): string | null {
    const arr = fieldErrors()[name];
    return arr && arr.length > 0 ? arr[0] ?? null : null;
  }

  function updateMember(index: number, patch: Partial<VisitMemberInput>): void {
    members.set(
      members().map((item, idx) => (idx === index ? { ...item, ...patch } : item)),
    );
  }

  async function handlePickLetter(): Promise<void> {
    formError.set(null);
    try {
      const picked = await pickVisitLetterFile();
      if (picked) letterFile.set(picked);
    } catch (err) {
      formError.set(err instanceof Error ? err.message : "Gagal memilih berkas surat.");
    }
  }

  async function handlePickPhoto(): Promise<void> {
    formError.set(null);
    try {
      const picked = await pickVisitorPhotoFile();
      if (picked) photoFile.set(picked);
    } catch (err) {
      formError.set(err instanceof Error ? err.message : "Gagal memilih foto.");
    }
  }

  async function handleSubmit(): Promise<void> {
    formError.set(null);
    fieldErrors.set({});
    const currentDetail = detail();
    if (!currentDetail) return;

    const tz = currentDetail.agency.operating_hours_json?.timezone;
    const startIso = buildRfc3339(visitDate(), startTime(), tz);
    const endIso = buildRfc3339(visitDate(), endTime(), tz);

    if (!departmentId()) {
      fieldErrors.set({ department_id: ["Unit Kerja tujuan wajib dipilih."] });
      formError.set("Mohon lengkapi Unit Kerja tujuan kunjungan.");
      return;
    }
    if (!startIso || !endIso) {
      formError.set("Format tanggal (YYYY-MM-DD) atau jam (HH:MM) tidak valid.");
      return;
    }
    if (!consentAccepted()) {
      fieldErrors.set({
        privacy_consent_accepted: ["Persetujuan privasi UU PDP wajib dicentang."],
      });
      formError.set("Anda harus menyetujui ketentuan privasi UU PDP terlebih dahulu.");
      return;
    }

    const parsedCount = Number.parseInt(plannedGuestCount(), 10);
    submitting.set(true);
    try {
      const res = await submitPublicVisit(props.slug, {
        department_id: departmentId()!,
        location_id: locationId(),
        meeting_room_id: meetingRoomId(),
        host_user_id: hostUserId(),
        party_type: partyType(),
        visitor_name: visitorName().trim(),
        visitor_origin: visitorOrigin().trim() || null,
        visitor_phone: visitorPhone().trim() || null,
        visitor_email: visitorEmail().trim() || null,
        id_doc_type: idDocNumber().trim() ? idDocType() : null,
        id_doc_number: idDocNumber().trim() || null,
        planned_guest_count:
          partyType() === "group" && Number.isFinite(parsedCount) && parsedCount > 0
            ? parsedCount
            : 1,
        purpose_category: purposeCategory() || "Lainnya",
        purpose_detail: purposeDetail().trim() || null,
        scheduled_start_at: startIso,
        scheduled_end_at: endIso,
        privacy_consent_accepted: consentAccepted(),
        members: partyType() === "group" ? members() : [],
        letterFile: letterFile()?.file ?? null,
        photoFile: photoFile()?.file ?? null,
      });
      createdResult.set(res);
    } catch (err) {
      if (err instanceof ApiError) {
        fieldErrors.set(err.errors);
        formError.set(err.firstError());
      } else {
        formError.set(
          err instanceof Error ? err.message : "Gagal mengirim pengajuan kunjungan.",
        );
      }
    } finally {
      submitting.set(false);
    }
  }

  return (
    <View class="gap-5">
      <View class="flex-row flex-wrap items-center justify-between gap-2">
        <AppButton
          testID="agency-back-home"
          label={id.common.backToHome}
          variant="secondary"
          size="sm"
          onPress={() => navigateTo({ name: "home" })}
        />
      </View>

      <If when={loading()}>
        <Card>
          <Text class="text-sm text-slate-600">{id.common.loading}</Text>
        </Card>
      </If>

      <If when={Boolean(loadError())}>
        <AlertBanner tone="danger" title="OPD Tidak Tersedia" message={loadError() ?? ""} />
      </If>

      <If when={Boolean(detail())}>
        {/* Agency Identity Banner */}
        <Card>
          <View class="flex-row flex-wrap items-center justify-between gap-4">
            <View class="flex-row items-center gap-3.5 flex-1 min-w-[260px]">
              <If
                when={Boolean(detail()?.agency.logo_object_key)}
                else={
                  <View class="w-14 h-14 rounded-xl bg-[#0f2d52] items-center justify-center">
                    <Text class="text-base font-bold text-white">
                      {detail()?.agency.short_name.slice(0, 4)}
                    </Text>
                  </View>
                }
              >
                <Image
                  src={agencyLogoUrl(props.slug)}
                  class="w-14 h-14 rounded-xl border border-slate-200 bg-white"
                />
              </If>
              <View class="flex-1 gap-0.5">
                <Text class="text-xs font-bold uppercase text-sky-800">
                  {detail()?.agency.short_name}
                </Text>
                <Text class="text-xl font-bold text-slate-900">
                  {detail()?.agency.name}
                </Text>
                <Text class="text-xs text-slate-600">
                  {id.visitForm.pageTitle}
                </Text>
              </View>
            </View>
            <View class="rounded-lg bg-slate-50 border border-slate-200 px-3.5 py-2.5 gap-1">
              <Text class="text-[11px] font-bold text-slate-700">
                {id.publicPortal.operatingHoursTitle}
              </Text>
              <Each of={summarizeOperatingHours(detail()?.agency.operating_hours_json).slice(0, 3)}>
                {(line) => <Text class="text-xs text-slate-600">{line()}</Text>}
              </Each>
            </View>
          </View>
        </Card>

        {/* Submission Success Receipt */}
        <If
          when={Boolean(createdResult())}
          else={
            <View class="gap-5">
              <If when={Boolean(formError())}>
                <AlertBanner
                  tone="danger"
                  title="Periksa Kembali Isian Formulir"
                  message={formError() ?? ""}
                />
              </If>

              {/* Section 1 */}
              <Card>
                <SectionHeader title={id.visitForm.sectionDestination} />
                <View class="flex-row flex-wrap gap-4">
                  <AppSelect
                    testID="visit-dept-select"
                    label={id.glossary.department}
                    required
                    searchable
                    items={departmentItems()}
                    value={departmentId()}
                    placeholder="Pilih Unit Kerja Tujuan"
                    error={fieldErr("department_id")}
                    onChange={(val) => {
                      departmentId.set(val);
                      hostUserId.set(null);
                    }}
                    class="flex-1 min-w-[240px]"
                  />
                  <AppSelect
                    testID="visit-location-select"
                    label={`${id.glossary.location} Kunjungan (${id.common.optionalField})`}
                    cleanable
                    items={locationItems()}
                    value={locationId()}
                    placeholder="Pilih Lokasi Kedatangan"
                    error={fieldErr("location_id")}
                    onChange={(val) => {
                      locationId.set(val);
                      const curRoom = selectedMeetingRoom();
                      if (val && curRoom && curRoom.location_id !== val) {
                        meetingRoomId.set(null);
                      }
                    }}
                    class="flex-1 min-w-[240px]"
                  />
                  <If when={(detail()?.meeting_rooms?.length ?? 0) > 0}>
                    <AppSelect
                      testID="visit-room-select"
                      label={`${id.glossary.meetingRoom} (${id.common.optionalField})`}
                      cleanable
                      items={meetingRoomItems()}
                      value={meetingRoomId()}
                      placeholder="Pilih ruang rapat"
                      error={fieldErr("meeting_room_id")}
                      onChange={(val) => {
                        meetingRoomId.set(val);
                        const room = (detail()?.meeting_rooms ?? []).find((r) => r.id === val);
                        if (room && !locationId()) {
                          locationId.set(room.location_id);
                        }
                      }}
                      class="flex-1 min-w-[240px]"
                    />
                  </If>
                  <AppSelect
                    testID="visit-host-select"
                    label={`${id.glossary.host} yang Ditemui (${id.common.optionalField})`}
                    searchable
                    cleanable
                    items={hostItems()}
                    value={hostUserId()}
                    placeholder="Pilih tuan rumah"
                    error={fieldErr("host_user_id")}
                    onChange={(val) => hostUserId.set(val)}
                    class="flex-1 min-w-[240px]"
                  />
                </View>
                <If when={Boolean(selectedMeetingRoom())}>
                  <View class="rounded-lg border border-sky-200 bg-sky-50/70 px-3 py-2 gap-0.5">
                    <Text class="text-xs font-bold text-[#0f2d52]">
                      {selectedMeetingRoom()?.name} ({selectedMeetingRoom()?.code}) · Kapasitas{" "}
                      {selectedMeetingRoom()?.capacity} orang
                    </Text>
                    <If when={(selectedMeetingRoom()?.facilities_json?.length ?? 0) > 0}>
                      <Text class="text-[11px] text-slate-600">
                        Fasilitas: {selectedMeetingRoom()?.facilities_json.join(", ")}
                      </Text>
                    </If>
                  </View>
                </If>
              </Card>

              {/* Section 2 */}
              <Card>
                <SectionHeader title={id.visitForm.sectionVisitor} />
                <If when={Boolean(ssoProvider()?.guest_autofill_enabled)}>
                  <View class="rounded-lg border border-sky-200 bg-sky-50/70 p-3.5 gap-2">
                    <View class="flex-row flex-wrap items-center justify-between gap-2">
                      <View class="flex-1 min-w-[220px] gap-0.5">
                        <Text class="text-xs font-bold text-[#0f2d52]">
                          {id.auth.ssoGuestTitle}
                        </Text>
                        <Text class="text-xs text-slate-600 leading-4">
                          {id.auth.ssoGuestDesc}
                        </Text>
                      </View>
                      <AppButton
                        testID="guest-sso-autofill-btn"
                        label={id.auth.ssoGuestButton}
                        size="sm"
                        variant="secondary"
                        busy={ssoAutofillBusy()}
                        onPress={() => {
                          const url = ssoBanjarmasinPintarUrl("guest_autofill", {
                            returnTo: `/opd/${props.slug}`,
                          });
                          void navigateToSsoRedirect(url);
                        }}
                      />
                    </View>
                  </View>
                </If>
                <If when={Boolean(ssoAutofillNotice())}>
                  <AlertBanner tone="info" message={ssoAutofillNotice() ?? ""} />
                </If>
                <View class="flex-row flex-wrap gap-2">
                  <AppButton
                    testID="party-individual-btn"
                    label="Kunjungan Individu"
                    variant={partyType() === "individual" ? "primary" : "secondary"}
                    size="sm"
                    onPress={() => partyType.set("individual")}
                  />
                  <AppButton
                    testID="party-group-btn"
                    label="Kunjungan Rombongan"
                    variant={partyType() === "group" ? "primary" : "secondary"}
                    size="sm"
                    onPress={() => partyType.set("group")}
                  />
                </View>

                <View class="flex-row flex-wrap gap-4">
                  <AppInput
                    testID="visit-visitor-name"
                    label="Nama Lengkap Tamu / Ketua Rombongan"
                    required
                    value={visitorName()}
                    placeholder="Nama lengkap sesuai identitas resmi"
                    error={fieldErr("visitor_name")}
                    onChange={(v) => visitorName.set(v)}
                    class="flex-1 min-w-[240px]"
                  />
                  <AppInput
                    testID="visit-visitor-origin"
                    label="Instansi / Lembaga / Asal"
                    value={visitorOrigin()}
                    placeholder="Contoh: Pemkab Bandung / PT Nusantara"
                    error={fieldErr("visitor_origin")}
                    onChange={(v) => visitorOrigin.set(v)}
                    class="flex-1 min-w-[240px]"
                  />
                </View>

                <View class="flex-row flex-wrap gap-4">
                  <AppInput
                    testID="visit-visitor-phone"
                    label="Nomor Telepon / WhatsApp"
                    keyboardType="phone-pad"
                    value={visitorPhone()}
                    placeholder="08xxxxxxxxxx"
                    error={fieldErr("visitor_phone")}
                    onChange={(v) => visitorPhone.set(v)}
                    class="flex-1 min-w-[220px]"
                  />
                  <AppInput
                    testID="visit-visitor-email"
                    label="Alamat Email (Untuk Pengiriman Token & Tiket)"
                    keyboardType="email-address"
                    value={visitorEmail()}
                    placeholder="nama@instansi.go.id"
                    error={fieldErr("visitor_email")}
                    onChange={(v) => visitorEmail.set(v)}
                    class="flex-1 min-w-[220px]"
                  />
                </View>

                <View class="flex-row flex-wrap gap-4">
                  <AppSelect
                    testID="visit-doc-type"
                    label="Jenis Identitas"
                    items={docTypeItems}
                    value={idDocType()}
                    error={fieldErr("id_doc_type")}
                    onChange={(val) => idDocType.set(val)}
                    class="w-[180px]"
                  />
                  <AppInput
                    testID="visit-doc-number"
                    label="Nomor Identitas (Di-masking & Dienkripsi UU PDP)"
                    value={idDocNumber()}
                    placeholder="Masukkan nomor identitas resmi"
                    error={fieldErr("id_doc_number")}
                    onChange={(v) => idDocNumber.set(v)}
                    class="flex-1 min-w-[220px]"
                  />
                </View>

                {/* Group Rombongan Block */}
                <If when={partyType() === "group"}>
                  <View class="rounded-xl border border-amber-200 bg-amber-50/50 p-4 gap-3">
                    <View class="flex-row flex-wrap items-center justify-between gap-2">
                      <Text class="text-sm font-bold text-slate-900">
                        Rincian {id.glossary.groupVisit}
                      </Text>
                      <If when={Boolean(detail()?.agency.require_letter_for_group)}>
                        <Badge
                          label="OPD mewajibkan lampiran surat tugas/permohonan"
                          tone="warning"
                        />
                      </If>
                    </View>
                    <AppInput
                      testID="visit-planned-count"
                      label="Perkiraan Total Jumlah Tamu Rombongan (Termasuk Ketua)"
                      keyboardType="numeric"
                      value={plannedGuestCount()}
                      error={fieldErr("planned_guest_count")}
                      onChange={(v) => plannedGuestCount.set(v)}
                      class="max-w-[280px]"
                    />
                    <Text class="text-xs font-semibold text-slate-700">
                      Daftar Nama Anggota Rombongan ({id.common.optionalField}):
                    </Text>
                    <Each of={members()} key="index">
                      {(member, idx) => (
                        <View class="flex-row flex-wrap items-end gap-2 bg-white border border-slate-200 rounded-lg p-3">
                          <AppInput
                            label={`Anggota #${idx() + 1}`}
                            placeholder="Nama Lengkap Anggota"
                            value={member().full_name}
                            onChange={(v) => updateMember(idx(), { full_name: v })}
                            class="flex-1 min-w-[180px]"
                          />
                          <AppInput
                            label="Jabatan / Peran"
                            placeholder="Staf / Analis"
                            value={member().title_or_role ?? ""}
                            onChange={(v) =>
                              updateMember(idx(), { title_or_role: v })
                            }
                            class="flex-1 min-w-[160px]"
                          />
                          <AppButton
                            label={id.visitForm.removeMember}
                            variant="danger"
                            size="sm"
                            onPress={() =>
                              members.set(members().filter((_, i) => i !== idx()))
                            }
                          />
                        </View>
                      )}
                    </Each>
                    <AppButton
                      testID="add-group-member-btn"
                      label={id.visitForm.addMember}
                      variant="secondary"
                      size="sm"
                      class="self-start"
                      onPress={() =>
                        members.set([
                          ...members(),
                          { full_name: "", title_or_role: "" },
                        ])
                      }
                    />
                  </View>
                </If>
              </Card>

              {/* Section 3 */}
              <Card>
                <SectionHeader title={id.visitForm.sectionSchedule} />
                <View class="flex-row flex-wrap gap-4">
                  <AppInput
                    testID="visit-date-input"
                    label="Tanggal Kunjungan (YYYY-MM-DD)"
                    required
                    value={visitDate()}
                    placeholder="2026-12-14"
                    onChange={(v) => visitDate.set(v)}
                    class="flex-1 min-w-[170px]"
                  />
                  <AppInput
                    testID="visit-start-time"
                    label="Jam Mulai (HH:MM)"
                    required
                    value={startTime()}
                    placeholder="09:00"
                    onChange={(v) => startTime.set(v)}
                    class="w-[150px]"
                  />
                  <AppInput
                    testID="visit-end-time"
                    label="Jam Selesai (HH:MM)"
                    required
                    value={endTime()}
                    placeholder="10:30"
                    error={fieldErr("scheduled_end_at")}
                    onChange={(v) => endTime.set(v)}
                    class="w-[150px]"
                  />
                </View>
                <AppSelect
                  testID="visit-purpose-category"
                  label="Kategori Keperluan"
                  required
                  items={purposeItems}
                  value={purposeCategory()}
                  error={fieldErr("purpose_category")}
                  onChange={(val) => purposeCategory.set(val)}
                />
                <AppInput
                  testID="visit-purpose-detail"
                  label="Rincian Maksud & Tujuan Kunjungan"
                  multiline
                  value={purposeDetail()}
                  placeholder="Jelaskan agenda singkat rapat, konsultasi, atau penyerahan berkas..."
                  error={fieldErr("purpose_detail")}
                  onChange={(v) => purposeDetail.set(v)}
                />
              </Card>

              {/* Section 4 Attachments */}
              <Card>
                <SectionHeader
                  title={id.visitForm.sectionAttachments}
                  subtitle="Lampiran disimpan pada penyimpanan objek internal instansi dan hanya dapat diakses pejabat berwenang."
                />
                <View class="flex-row flex-wrap gap-4">
                  <View class="flex-1 min-w-[260px] rounded-xl border border-slate-200 bg-slate-50 p-4 gap-2">
                    <Text class="text-xs font-bold text-slate-800">
                      Surat Tugas / Permohonan Resmi
                      {partyType() === "group" && detail()?.agency.require_letter_for_group
                        ? " (Wajib untuk Rombongan)"
                        : " (Opsional)"}
                    </Text>
                    <Text class="text-xs text-slate-600">{id.visitForm.letterHint}</Text>
                    <If when={Boolean(letterFile())}>
                      <Text class="text-xs text-emerald-800 font-medium">
                        Terpilih: {letterFile()?.name} (
                        {formatFileSize(letterFile()?.size ?? 0)})
                      </Text>
                    </If>
                    <View class="flex-row flex-wrap gap-2">
                      <AppButton
                        testID="visit-pick-letter-btn"
                        label={id.visitForm.pickLetterBtn}
                        variant="secondary"
                        size="sm"
                        onPress={() => void handlePickLetter()}
                      />
                      <If when={Boolean(letterFile())}>
                        <AppButton
                          label={id.visitForm.clearFile}
                          variant="ghost"
                          size="sm"
                          onPress={() => letterFile.set(null)}
                        />
                      </If>
                    </View>
                    <If when={Boolean(fieldErr("letter"))}>
                      <Text class="text-xs text-red-700">{fieldErr("letter")}</Text>
                    </If>
                  </View>

                  <View class="flex-1 min-w-[260px] rounded-xl border border-slate-200 bg-slate-50 p-4 gap-2">
                    <Text class="text-xs font-bold text-slate-800">
                      Foto Tamu / Identitas (Opsional)
                    </Text>
                    <Text class="text-xs text-slate-600">{id.visitForm.photoHint}</Text>
                    <If when={Boolean(photoFile())}>
                      <Text class="text-xs text-emerald-800 font-medium">
                        Terpilih: {photoFile()?.name} (
                        {formatFileSize(photoFile()?.size ?? 0)})
                      </Text>
                    </If>
                    <View class="flex-row flex-wrap gap-2">
                      <AppButton
                        testID="visit-pick-photo-btn"
                        label={id.visitForm.pickPhotoBtn}
                        variant="secondary"
                        size="sm"
                        onPress={() => void handlePickPhoto()}
                      />
                      <If when={Boolean(photoFile())}>
                        <AppButton
                          label={id.visitForm.clearFile}
                          variant="ghost"
                          size="sm"
                          onPress={() => photoFile.set(null)}
                        />
                      </If>
                    </View>
                    <If when={Boolean(fieldErr("photo"))}>
                      <Text class="text-xs text-red-700">{fieldErr("photo")}</Text>
                    </If>
                  </View>
                </View>
              </Card>

              {/* Section 5 Consent */}
              <Card>
                <SectionHeader title={id.visitForm.sectionConsent} />
                <AppCheckbox
                  testID="visit-consent-checkbox"
                  checked={consentAccepted()}
                  invalid={Boolean(fieldErr("privacy_consent_accepted"))}
                  label={id.visitForm.consentText}
                  onChange={(checked) => consentAccepted.set(checked)}
                />
                <If when={Boolean(fieldErr("privacy_consent_accepted"))}>
                  <Text class="text-xs text-red-700">
                    {fieldErr("privacy_consent_accepted")}
                  </Text>
                </If>
                <View class="flex-row flex-wrap items-center justify-end gap-3 pt-2">
                  <AppButton
                    testID="visit-submit-btn"
                    label={id.visitForm.submitButton}
                    busy={submitting()}
                    onPress={() => void handleSubmit()}
                  />
                </View>
                <If when={Boolean(selectedMeetingRoom())}>
                  <View class="rounded-lg border border-sky-200 bg-sky-50/70 px-3 py-2 gap-0.5">
                    <Text class="text-xs font-bold text-[#0f2d52]">
                      {selectedMeetingRoom()?.name} ({selectedMeetingRoom()?.code}) · Kapasitas{" "}
                      {selectedMeetingRoom()?.capacity} orang
                    </Text>
                    <If when={(selectedMeetingRoom()?.facilities_json?.length ?? 0) > 0}>
                      <Text class="text-[11px] text-slate-600">
                        Fasilitas: {selectedMeetingRoom()?.facilities_json.join(", ")}
                      </Text>
                    </If>
                  </View>
                </If>
              </Card>
            </View>
          }
        >
          {/* Created Confirmation Card */}
          <Card class="border-emerald-300 bg-emerald-50/40">
            <SectionHeader
              title={id.visitForm.successTitle}
              subtitle={id.visitForm.successHint}
            />

            <If when={(createdResult()?.warnings?.length ?? 0) > 0}>
              <View class="gap-2">
                <Each of={createdResult()?.warnings ?? []}>
                  {(warn) => (
                    <AlertBanner
                      tone="warning"
                      title="Peringatan Jadwal (Non-Blocking)"
                      message={warn().message}
                    />
                  )}
                </Each>
              </View>
            </If>

            <View class="rounded-xl bg-white border border-emerald-200 p-4 gap-3">
              <View class="flex-row flex-wrap gap-6">
                <View class="gap-0.5">
                  <Text class="text-xs text-slate-500">Kode Kunjungan</Text>
                  <Text class="text-lg font-bold text-[#0f2d52]">
                    {createdResult()?.visit_code}
                  </Text>
                </View>
                <View class="gap-0.5 flex-1 min-w-[200px]">
                  <Text class="text-xs text-slate-500">
                    Token Pelacakan Rahasia
                  </Text>
                  <Text class="text-sm font-mono font-semibold text-slate-900">
                    {createdResult()?.tracking_token}
                  </Text>
                </View>
              </View>

              <View class="flex-row flex-wrap gap-2 pt-2">
                <AppButton
                  testID="visit-open-tracking-btn"
                  label={id.visitForm.openTrackingButton}
                  variant="success"
                  onPress={() => {
                    const res = createdResult();
                    if (!res) return;
                    navigateTo({
                      name: "track",
                      code: res.visit_code,
                      token: res.tracking_token,
                    });
                  }}
                />
                <AppButton
                  label={id.visitForm.copyTrackingLink}
                  variant="secondary"
                  onPress={async () => {
                    const res = createdResult();
                    if (!res) return;
                    const rel = routeToUrlPath({
                      name: "track",
                      code: res.visit_code,
                      token: res.tracking_token,
                    });
                    await Clipboard.writeText(rel);
                    copyFeedback.set(id.common.copied);
                  }}
                />
              </View>
              <If when={Boolean(copyFeedback())}>
                <Text class="text-xs font-semibold text-emerald-700">
                  {copyFeedback()}
                </Text>
              </If>
            </View>
          </Card>
        </If>
      </If>
    </View>
  );
}
