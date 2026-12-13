import { cleanup, effect, Image, signal, Text, untracked, View, windowSize, type JSX } from "nsh";

import {
  agencyLogoUrl,
  ApiError,
  cancelPublicVisit,
  confirmPublicVisitReschedule,
  getPublicVisitDetail,
  openExternalUrl,
  publicPrintablePassUrl,
  publicQrImageUrl,
  submitPublicVisitSurvey,
} from "../api/client";
import type { PublicVisitDetailResponse, SubmitVisitSurveyInput } from "../api/types";
import {
  AlertBanner,
  AppButton,
  AppInput,
  Badge,
  Card,
  EmptyState,
  ModalDialog,
  SectionHeader,
  VisitStatusBadge,
} from "../components/ui";
import { id } from "../i18n/id";
import { formatDateTimeId, formatTimeRangeId } from "../platform/format";
import { parseQrVisitInput } from "../platform/scanner";
import { navigateTo } from "../router";

export function TrackingTicketPage(props: {
  initialCode: string;
  initialToken: string;
}): JSX.Element {
  const codeInput = signal(props.initialCode);
  const tokenInput = signal(props.initialToken);
  const detail = signal<PublicVisitDetailResponse | null>(null);
  const loading = signal(false);
  const error = signal<string | null>(null);
  const actionBusy = signal(false);
  const feedback = signal<string | null>(null);

  const landscape = () => windowSize().width > windowSize().height;
  const activeCard = () => detail()?.data.status === "checked_in";
  const showLookup = signal(false);
  const verifiedToken = signal("");

  const cancelModalOpen = signal(false);
  const cancelReason = signal("");

  type IkmKey = keyof Omit<SubmitVisitSurveyInput, "feedback_comment" | "submitted_channel">;
  const surveyScores = signal<Record<IkmKey, number>>({
    u1_persyaratan: 4,
    u2_prosedur: 4,
    u3_waktu: 4,
    u4_biaya: 4,
    u5_produk: 4,
    u6_kompetensi: 4,
    u7_perilaku: 4,
    u8_pengaduan: 4,
    u9_sarana: 4,
  });
  const surveyComment = signal("");
  const surveyBusy = signal(false);
  const surveyError = signal<string | null>(null);

  async function loadVisit(code: string, token: string): Promise<void> {
    const cleanCode = code.trim().toUpperCase();
    const cleanToken = token.trim();
    if (!cleanCode || !cleanToken) {
      detail.set(null);
      error.set("Masukkan kode kunjungan dan token pelacakan.");
      return;
    }
    loading.set(true);
    error.set(null);
    feedback.set(null);
    try {
      const res = await getPublicVisitDetail(cleanCode, cleanToken);
      verifiedToken.set(cleanToken);
      showLookup.set(false);
      detail.set(res);
      codeInput.set(cleanCode);
      tokenInput.set(cleanToken);
    } catch (err) {
      detail.set(null);
      error.set(
        err instanceof ApiError
          ? err.firstError()
          : "Tiket Kunjungan tidak ditemukan atau token tidak valid.",
      );
    } finally {
      loading.set(false);
    }
  }

  effect(() => {
    const code = props.initialCode;
    const token = props.initialToken;
    untracked(() => {
      codeInput.set(code);
      tokenInput.set(token);
      if (code && token) {
        void loadVisit(code, token);
      }
    });
  });

  // Refresh the displayed visit without overwriting edits in the lookup form.
  let refreshing = false;
  const refreshTimer = setInterval(async () => {
    const current = detail();
    if (!current || loading() || refreshing || actionBusy() ||
        (current.data.status !== "approved" && !activeCard())) return;
    refreshing = true;
    try {
      const latest = await getPublicVisitDetail(current.data.visit_code, verifiedToken());
      if (current === detail() && !loading()) detail.set(latest);
    } catch {
      if (current === detail() && !loading() && activeCard()) {
        detail.set(null);
        error.set("Status kartu belum dapat diverifikasi. Silakan lacak kembali.");
      }
    } finally {
      refreshing = false;
    }
  }, 30000);
  cleanup(() => clearInterval(refreshTimer));

  function handleLookup(): void {
    if (loading()) return;
    feedback.set(null);
    if (!codeInput().trim() || !tokenInput().trim()) {
      detail.set(null);
      error.set("Masukkan kode kunjungan dan token pelacakan.");
      return;
    }
    const code = codeInput().trim().toUpperCase();
    const token = tokenInput().trim();
    if (code === props.initialCode && token === props.initialToken) {
      void loadVisit(code, token);
      return;
    }
    navigateTo({ name: "track", code, token }, "replace");
  }

  async function handleConfirmReschedule(): Promise<void> {
    const cur = detail();
    if (!cur) return;
    actionBusy.set(true);
    error.set(null);
    try {
      const updated = await confirmPublicVisitReschedule(
        cur.data.visit_code,
        tokenInput(),
      );
      detail.set(updated);
      feedback.set(
        "Jadwal baru berhasil disetujui. Tiket Kunjungan QR kini aktif.",
      );
    } catch (err) {
      error.set(
        err instanceof ApiError
          ? err.firstError()
          : "Gagal mengonfirmasi jadwal baru.",
      );
    } finally {
      actionBusy.set(false);
    }
  }

  async function handleConfirmCancel(): Promise<void> {
    const cur = detail();
    if (!cur) return;
    actionBusy.set(true);
    error.set(null);
    try {
      const updated = await cancelPublicVisit(
        cur.data.visit_code,
        tokenInput(),
        cancelReason().trim() || null,
      );
      detail.set(updated);
      cancelModalOpen.set(false);
      cancelReason.set("");
      feedback.set("Kunjungan berhasil dibatalkan.");
    } catch (err) {
      error.set(
        err instanceof ApiError
          ? err.firstError()
          : "Gagal membatalkan kunjungan.",
      );
    } finally {
      actionBusy.set(false);
    }
  }

  function setSurveyScore(key: IkmKey, val: number): void {
    surveyScores.set({ ...surveyScores(), [key]: val });
  }

  async function handleSubmitSurvey(): Promise<void> {
    const cur = detail();
    if (!cur) return;
    surveyError.set(null);
    surveyBusy.set(true);
    try {
      const updated = await submitPublicVisitSurvey(
        cur.data.visit_code,
        tokenInput(),
        {
          ...surveyScores(),
          feedback_comment: surveyComment().trim() || null,
          submitted_channel: "web_tracking",
        },
      );
      detail.set(updated);
      surveyComment.set("");
      feedback.set("Terima kasih! Penilaian Survei Kepuasan Masyarakat (IKM) Anda berhasil dicatat.");
    } catch (err) {
      surveyError.set(
        err instanceof ApiError
          ? err.firstError()
          : "Gagal mengirim Survei Kepuasan Masyarakat.",
      );
    } finally {
      surveyBusy.set(false);
    }
  }

  return (
    <View class="gap-5">
      <View class="flex-row flex-wrap items-center justify-between gap-2">
        <AppButton
          label={id.common.backToHome}
          variant="secondary"
          size="sm"
          onPress={() => navigateTo({ name: "home" })}
        />
      </View>

      <If when={!loading() && activeCard()}>
        <View
          testID={landscape() ? "digital-card-landscape" : "digital-card-portrait"}
          class={landscape()
            ? "flex-row items-center gap-4 bg-white border border-teal-700 rounded-xl p-4"
            : "items-center gap-3 bg-white border border-teal-700 rounded-xl p-4"}
        >
          <View class={landscape() ? "flex-1 min-w-0 gap-2" : "items-center gap-2"}>
            <If when={Boolean(detail()?.agency.logo_object_key)}>
              <Image src={agencyLogoUrl(detail()?.agency.slug ?? "")}
                accessibilityLabel="Logo OPD" class={landscape() ? "w-8 h-8" : "w-12 h-12"} />
            </If>
            <Text class="font-bold text-sky-900">{detail()?.agency.name}</Text>
            <Text class="text-xs font-bold uppercase text-teal-800">Kartu Tamu Digital</Text>
            <Text class="text-2xl font-bold text-slate-900">{detail()?.data.visitor_name}</Text>
            <If when={Boolean(detail()?.data.visitor_origin)}>
              <Text class="text-sm text-slate-600">{detail()?.data.visitor_origin}</Text>
            </If>
            <Text class="text-sm font-semibold">Tujuan · {detail()?.department?.name ?? "—"}</Text>
            <If when={Boolean(detail()?.data.visitor_badge_number)}>
              <Text class="font-semibold">Nomor kartu · {detail()?.data.visitor_badge_number}</Text>
            </If>
            <Text class="text-xs text-slate-600">Masuk · {formatDateTimeId(detail()?.data.checked_in_at)}</Text>
          </View>
          <View class="items-center gap-2">
            <Image
              src={publicQrImageUrl(detail()?.data.visit_code ?? "", verifiedToken(), "png")}
              accessibilityLabel="Kode QR Kartu Tamu Digital"
              class={landscape() && windowSize().height < 440 ? "w-36 h-36 bg-white" : "w-48 h-48 bg-white"}
            />
            <Text class="font-mono font-bold">{detail()?.data.visit_code}</Text>
            <Badge label="Berlaku hingga check-out" tone="success" class="self-center" />
          </View>
        </View>
        <AppButton label={showLookup() ? "Tutup pencarian" : "Lacak kunjungan lain"}
          variant="secondary" onPress={() => showLookup.set(!showLookup())} />
      </If>

      <If when={!activeCard() || showLookup()}>
        <Card>
          <SectionHeader
            title={id.tracking.pageTitle}
            subtitle={id.tracking.lookupHeading}
          />
          <View class="flex-row flex-wrap items-end gap-3">
            <AppInput
              testID="track-code-input"
              label="Kode Kunjungan / Tautan"
              value={codeInput()}
              placeholder="BJM-2026120001"
              onChange={(val) => {
                const parsed = parseQrVisitInput(val);
                codeInput.set(parsed.visitCode || val);
                if (parsed.trackingToken) {
                  tokenInput.set(parsed.trackingToken);
                }
              }}
              onSubmit={handleLookup}
              class="flex-1 min-w-[220px]"
            />
            <AppInput
              testID="track-token-input"
              label="Token Pelacakan"
              value={tokenInput()}
              placeholder="Token rahasia"
              onChange={(val) => tokenInput.set(val)}
              onSubmit={handleLookup}
              class="flex-1 min-w-[220px]"
            />
            <AppButton
              testID="track-lookup-btn"
              label={id.publicPortal.trackSubmit}
              busy={loading()}
              onPress={handleLookup}
            />
          </View>
        </Card>

      </If>
      <If when={Boolean(error())}>
        <AlertBanner tone="danger" message={error() ?? ""} />
      </If>

      <If when={Boolean(feedback())}>
        <AlertBanner tone="success" message={feedback() ?? ""} />
      </If>

      <If when={loading()}>
        <Card>
          <Text class="text-sm text-slate-600">{id.common.loading}</Text>
        </Card>
      </If>

      <If when={!loading() && !detail() && !error()}>
        <EmptyState
          title="Silakan Masukkan Kode Kunjungan & Token Pelacakan"
          description="Tautan pelacakan unik diberikan setelah Anda mengirim formulir permohonan kunjungan."
        />
      </If>

      <If when={!loading() && Boolean(detail())}>
        <Card>
          <View class="flex-row flex-wrap items-start justify-between gap-4 border-b border-slate-200 pb-4">
            <View class="gap-1">
              <Text class="text-xs font-bold uppercase text-sky-800">
                {detail()?.agency.name}
              </Text>
              <Text class="text-2xl font-bold text-slate-900">
                {detail()?.data.visit_code}
              </Text>
              <Text class="text-sm text-slate-600">
                {detail()?.data.visitor_name}
                {detail()?.data.visitor_origin
                  ? ` · ${detail()?.data.visitor_origin}`
                  : ""}
              </Text>
            </View>
            <View class="items-end gap-2">
              <VisitStatusBadge status={detail()?.data.status ?? "submitted"} />
              <Badge
                label={
                  id.partyTypes[detail()?.data.party_type ?? "individual"] ??
                  "Individu"
                }
                tone="neutral"
              />
            </View>
          </View>

          {/* Reschedule Confirmation Callout */}
          <If when={Boolean(detail()?.can_confirm_reschedule)}>
            <View class="rounded-xl border border-amber-300 bg-amber-50 p-4 gap-3">
              <Text class="text-sm font-bold text-amber-950">
                OPD Mengusulkan Perubahan Jadwal Kunjungan
              </Text>
              <Text class="text-xs text-amber-900">
                Jadwal baru yang diusulkan:{" "}
                {formatTimeRangeId(
                  detail()?.data.scheduled_start_at,
                  detail()?.data.scheduled_end_at,
                )}
              </Text>
              <AppButton
                testID="track-confirm-reschedule-btn"
                label={id.tracking.confirmRescheduleBtn}
                variant="success"
                busy={actionBusy()}
                onPress={() => void handleConfirmReschedule()}
              />
            </View>
          </If>

          {/* Visit Metadata + QR Pass */}
          <View class="flex-row flex-wrap gap-5">
            <View class="flex-1 min-w-[280px] gap-3">
              <InfoRow
                label={id.glossary.department}
                value={
                  detail()?.department
                    ? `${detail()?.department?.code} — ${detail()?.department?.name}`
                    : "-"
                }
              />
              <InfoRow
                label={id.glossary.location}
                value={detail()?.location?.name ?? "Menunggu penetapan"}
              />
              <If when={Boolean(detail()?.meeting_room)}>
                <InfoRow
                  label={id.glossary.meetingRoom}
                  value={`${detail()?.meeting_room?.name ?? ""} (${detail()?.meeting_room?.code ?? ""}${detail()?.meeting_room?.floor_label ? ` · ${detail()?.meeting_room?.floor_label}` : ""})`}
                />
              </If>
              <InfoRow
                label={id.glossary.host}
                value={detail()?.host?.full_name ?? "Belum ditentukan"}
              />
              <InfoRow
                label="Jadwal Kunjungan"
                value={formatTimeRangeId(
                  detail()?.data.scheduled_start_at,
                  detail()?.data.scheduled_end_at,
                )}
              />
              <InfoRow
                label="Keperluan"
                value={`${detail()?.data.purpose_category ?? "-"}${
                  detail()?.data.purpose_detail
                    ? ` — ${detail()?.data.purpose_detail}`
                    : ""
                }`}
              />
              <InfoRow
                label="Kontak & Identitas (Tersamarkan)"
                value={`${detail()?.data.visitor_phone_masked ?? "-"} · ${
                  detail()?.data.id_doc_number_masked ?? "-"
                }`}
              />
              <If when={Boolean(detail()?.data.visitor_badge_number)}>
                <InfoRow
                  label={`Nomor ${id.glossary.visitorBadge}`}
                  value={detail()?.data.visitor_badge_number ?? "-"}
                />
              </If>
            </View>

            <If when={!activeCard()}>
              <View class="w-full sm:w-[290px] rounded-xl border border-slate-300 bg-slate-50 p-4 items-center gap-3">
                <Text class="text-sm font-bold text-slate-900">
                  {id.tracking.qrHeading}
                </Text>
                <If
                  when={Boolean(detail()?.has_qr_pass)}
                  else={
                    <Text class="text-xs text-slate-600 text-center py-4">
                      {id.tracking.qrUnavailableHint}
                    </Text>
                  }
                >
                  <Image
                    src={publicQrImageUrl(
                      detail()?.data.visit_code ?? "",
                      tokenInput(),
                      "svg",
                    )}
                    accessibilityLabel="Kode QR Tiket Kunjungan"
                    class="w-44 h-44 bg-white p-2 rounded-lg border border-slate-200"
                  />
                  <Text class="text-xs font-mono font-bold text-slate-800">
                    {detail()?.data.visit_code}
                  </Text>
                  <AppButton
                    testID="track-open-pass-btn"
                    label={id.tracking.openPrintablePass}
                    class="w-full"
                    onPress={() =>
                      void openExternalUrl(
                        publicPrintablePassUrl(
                          detail()?.data.visit_code ?? "",
                          tokenInput(),
                        ),
                      )
                    }
                  />
                  <AppButton
                    testID="track-download-png-btn"
                    label={id.tracking.downloadQrPng}
                    variant="secondary"
                    size="sm"
                    class="w-full"
                    onPress={() =>
                      void openExternalUrl(
                        publicQrImageUrl(
                          detail()?.data.visit_code ?? "",
                          tokenInput(),
                          "png",
                        ),
                      )
                    }
                  />
                </If>
              </View>
            </If>
          </View>

          {/* Rombongan Members */}
          <If when={(detail()?.members?.length ?? 0) > 0}>
            <View class="gap-2 pt-2 border-t border-slate-200">
              <Text class="text-sm font-bold text-slate-900">
                {id.tracking.membersTitle} ({detail()?.members.length})
              </Text>
              <View class="gap-1.5">
                <Each of={detail()?.members ?? []}>
                  {(member) => (
                    <View class="flex-row items-center justify-between rounded-lg bg-slate-50 border border-slate-200 px-3 py-2">
                      <Text class="flex-1 mr-2 text-xs font-medium text-slate-800">
                        {member().full_name}
                        {member().title_or_role
                          ? ` — ${member().title_or_role}`
                          : ""}
                      </Text>
                      <Badge
                        label={member().checked_in ? "Hadir" : "Terdaftar"}
                        tone={member().checked_in ? "success" : "neutral"}
                      />
                    </View>
                  )}
                </Each>
              </View>
            </View>
          </If>

          {/* Cancel Action */}
          <If when={Boolean(detail()?.can_cancel)}>
            <View class="flex-row justify-end border-t border-slate-200 pt-3">
              <AppButton
                testID="track-cancel-open-btn"
                label={id.tracking.cancelVisitBtn}
                variant="danger"
                size="sm"
                onPress={() => cancelModalOpen.set(true)}
              />
            </View>
          </If>
        </Card>

        {/* IKM Survey Section (PermenPANRB No. 14/2017) */}
        <If when={Boolean(detail()?.survey_eligible) && !detail()?.survey}>
          <Card>
            <SectionHeader
              title={id.ikm.title}
              subtitle={id.ikm.subtitle}
            />
            <If when={Boolean(surveyError())}>
              <AlertBanner tone="danger" message={surveyError() ?? ""} />
            </If>
            <View class="gap-3">
              <Each of={id.ikm.elements}>
                {(el) => (
                  <View class="rounded-xl border border-slate-200 bg-slate-50/70 p-3 gap-2">
                    <View class="gap-0.5">
                      <Text class="text-xs font-bold text-[#0f2d52]">
                        {el().code}. {el().label}
                      </Text>
                      <Text class="text-[11px] text-slate-600">{el().desc}</Text>
                    </View>
                    <View class="flex-row flex-wrap gap-2">
                      <Each of={id.ikm.scoreLabels}>
                        {(opt) => {
                          const selected = () =>
                            surveyScores()[el().key as IkmKey] === opt().value;
                          return (
                            <AppButton
                              testID={`ikm-${el().key}-${opt().value}`}
                              label={`${opt().short} · ${opt().label}`}
                              size="sm"
                              variant={selected() ? "primary" : "secondary"}
                              onPress={() =>
                                setSurveyScore(el().key as IkmKey, opt().value)
                              }
                            />
                          );
                        }}
                      </Each>
                    </View>
                  </View>
                )}
              </Each>
              <AppInput
                testID="ikm-comment-input"
                label={id.ikm.commentLabel}
                multiline
                value={surveyComment()}
                placeholder={id.ikm.commentPlaceholder}
                onChange={(val) => surveyComment.set(val)}
              />
              <View class="flex-row justify-end">
                <AppButton
                  testID="ikm-submit-btn"
                  label={id.ikm.submitButton}
                  variant="success"
                  busy={surveyBusy()}
                  onPress={() => void handleSubmitSurvey()}
                />
              </View>
            </View>
          </Card>
        </If>

        <If when={Boolean(detail()?.survey)}>
          <Card>
            <SectionHeader
              title={id.ikm.submittedTitle}
              subtitle={`Dikirim pada ${formatDateTimeId(detail()?.survey?.submitted_at)}`}
              right={
                <Badge
                  label={`Mutu ${detail()?.survey?.service_grade ?? "-"} (${detail()?.survey?.service_label ?? "-"})`}
                  tone="success"
                />
              }
            />
            <View class="flex-row flex-wrap gap-3">
              <View class="rounded-lg border border-emerald-200 bg-emerald-50 px-4 py-2.5">
                <Text class="text-[11px] text-emerald-800 font-semibold">Nilai IKM Konversi</Text>
                <Text class="text-xl font-bold text-emerald-950">
                  {detail()?.survey?.ikm_value.toFixed(2)} / 100
                </Text>
              </View>
              <View class="rounded-lg border border-slate-200 bg-slate-50 px-4 py-2.5">
                <Text class="text-[11px] text-slate-600 font-semibold">Nilai Rata-Rata (NRR)</Text>
                <Text class="text-xl font-bold text-slate-900">
                  {detail()?.survey?.nrr_score.toFixed(2)} / 4.00
                </Text>
              </View>
            </View>
            <If when={Boolean(detail()?.survey?.feedback_comment)}>
              <Text class="text-xs text-slate-700 pt-1">
                Saran Anda: "{detail()?.survey?.feedback_comment}"
              </Text>
            </If>
          </Card>
        </If>

        {/* Timeline Events */}
        <Card>
          <SectionHeader title={id.tracking.timelineTitle} />
          <View class="gap-2">
            <Each of={detail()?.events ?? []}>
              {(ev) => (
                <View class="rounded-lg border border-slate-200 bg-slate-50 px-3.5 py-2.5 gap-1">
                  <View class="flex-row flex-wrap items-center justify-between gap-2">
                    <Text class="text-xs font-bold text-slate-900">
                      {id.eventLabels[ev().event_type] ?? ev().event_type}
                    </Text>
                    <Text class="text-[11px] text-slate-500">
                      {formatDateTimeId(ev().created_at)}
                    </Text>
                  </View>
                  <If when={Boolean(ev().note)}>
                    <Text class="text-xs text-slate-700">Catatan: {ev().note}</Text>
                  </If>
                </View>
              )}
            </Each>
          </View>
        </Card>
      </If>

      {/* Cancel Dialog */}
      <ModalDialog
        open={cancelModalOpen()}
        title={id.tracking.cancelDialogTitle}
        onClose={() => cancelModalOpen.set(false)}
        footer={
          <>
            <AppButton
              label={id.common.close}
              variant="secondary"
              onPress={() => cancelModalOpen.set(false)}
            />
            <AppButton
              testID="track-cancel-confirm-btn"
              label={id.tracking.confirmCancelSubmit}
              variant="danger"
              busy={actionBusy()}
              onPress={() => void handleConfirmCancel()}
            />
          </>
        }
      >
        <AppInput
          testID="track-cancel-reason"
          label={id.tracking.cancelReasonLabel}
          multiline
          value={cancelReason()}
          placeholder="Contoh: Jadwal rapat instansi ditunda..."
          onChange={(val) => cancelReason.set(val)}
        />
      </ModalDialog>
    </View>
  );
}

function InfoRow(props: { label: string; value: string }): JSX.Element {
  return (
    <View class="border-b border-slate-100 pb-2 gap-0.5">
      <Text class="text-[11px] font-semibold text-slate-500">{props.label}</Text>
      <Text class="text-sm font-medium text-slate-900">{props.value}</Text>
    </View>
  );
}
