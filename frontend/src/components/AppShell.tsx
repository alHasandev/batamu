import { signal, Scroll, Text, View, type JSX } from "nsh";
import { Button } from "nsh/base";

import {
  ApiError,
  changeStaffPassword,
  listNotifications,
  markNotificationRead,
} from "../api/client";
import type { NotificationView } from "../api/types";
import { id } from "../i18n/id";
import { formatDateTimeId } from "../platform/format";
import { isNativePlatform } from "../platform/serverConfig";
import { currentRoute, navigateTo } from "../router";
import { currentUser, performLogout } from "../state/session";
import {
  openServerSettingsModal,
  ServerSettingsModal,
} from "./ServerSettingsModal";
import {
  AlertBanner,
  AppButton,
  AppInput,
  Badge,
  EmptyState,
  ModalDialog,
} from "./ui";

const notificationsOpen = signal(false);
const passwordModalOpen = signal(false);
const notificationsList = signal<NotificationView[]>([]);
const unreadCount = signal(0);
const notifLoading = signal(false);
const notifError = signal<string | null>(null);

const currentPwd = signal("");
const newPwd = signal("");
const confirmPwd = signal("");
const pwdBusy = signal(false);
const pwdError = signal<string | null>(null);
const pwdSuccess = signal<string | null>(null);

async function loadInAppNotifications(): Promise<void> {
  const user = currentUser();
  if (!user || !user.agency_id || user.role === "super_admin" || user.role === "executive") {
    return;
  }
  notifLoading.set(true);
  notifError.set(null);
  try {
    const res = await listNotifications(false);
    notificationsList.set(res.data);
    unreadCount.set(res.unread_count);
  } catch (err) {
    notifError.set(err instanceof Error ? err.message : "Gagal memuat notifikasi.");
  } finally {
    notifLoading.set(false);
  }
}

export async function refreshUnreadBadge(): Promise<void> {
  await loadInAppNotifications();
}

async function handleMarkRead(notifId: string): Promise<void> {
  try {
    const res = await markNotificationRead(notifId);
    notificationsList.set(
      notificationsList().map((item) => (item.id === notifId ? res.data : item)),
    );
    unreadCount.set(res.unread_count);
  } catch (err) {
    notifError.set(err instanceof Error ? err.message : "Gagal menandai notifikasi.");
  }
}

async function handleChangePassword(): Promise<void> {
  pwdError.set(null);
  pwdSuccess.set(null);
  if (!currentPwd() || !newPwd() || !confirmPwd()) {
    pwdError.set("Seluruh kolom kata sandi wajib diisi.");
    return;
  }
  pwdBusy.set(true);
  try {
    const res = await changeStaffPassword({
      current_password: currentPwd(),
      password: newPwd(),
      password_confirmation: confirmPwd(),
    });
    pwdSuccess.set(res.message || "Kata sandi berhasil diperbarui.");
    currentPwd.set("");
    newPwd.set("");
    confirmPwd.set("");
  } catch (err) {
    pwdError.set(
      err instanceof ApiError ? err.firstError() : "Gagal mengubah kata sandi.",
    );
  } finally {
    pwdBusy.set(false);
  }
}

function notificationSummary(item: NotificationView): {
  title: string;
  body: string;
} {
  const p = item.payload_json ?? {};
  const code = typeof p.visit_code === "string" ? p.visit_code : "";
  const visitor = typeof p.visitor_name === "string" ? p.visitor_name : "";
  switch (item.template) {
    case "visit.submitted":
      return {
        title: `Permohonan Baru ${code}`,
        body: `${visitor} mengajukan kunjungan yang menunggu tinjauan TU / Tuan Rumah.`,
      };
    case "visit.walk_in_created":
      return {
        title: `Tamu Langsung ${code}`,
        body: `${visitor} telah terdaftar dan check-in di lobi.`,
      };
    case "visit.delegated":
      return {
        title: `Pelimpahan Kunjungan ${code}`,
        body: `Kunjungan oleh ${visitor} dialihkan kepada Unit Kerja / Tuan Rumah Anda.`,
      };
    case "visit.reschedule_confirmed":
      return {
        title: `Jadwal Baru Disetujui ${code}`,
        body: `${visitor} mengonfirmasi usulan jadwal ulang kunjungan.`,
      };
    case "visit.cancelled":
      return {
        title: `Kunjungan Dibatalkan ${code}`,
        body: `${visitor} membatalkan permohonan kunjungan.`,
      };
    case "visit.vip_alert":
      return {
        title: `PRIORITAS VIP ${code}`,
        body: `${visitor} berstatus Tamu VIP${typeof p.meeting_room_name === "string" && p.meeting_room_name ? ` · Ruang: ${p.meeting_room_name}` : ""}${typeof p.parking_slot === "string" && p.parking_slot ? ` · Parkir: ${p.parking_slot}` : ""}.`,
      };
    default:
      return {
        title: item.template,
        body: code ? `Kode Kunjungan: ${code}` : "Pembaruan aktivitas kunjungan OPD.",
      };
  }
}

export function AppShell(props: {
  children?: JSX.Element;
  hideHeaderNav?: boolean;
}): JSX.Element {
  const user = () => currentUser();
  const routeName = () => currentRoute().name;

  const canSeeReceptionist = () => {
    const r = user()?.role;
    return r === "receptionist" || r === "agency_admin";
  };
  const canSeeApprovals = () => {
    const r = user()?.role;
    return r === "approver_host" || r === "agency_admin";
  };
  const canSeeAgencyAdmin = () => {
    const u = user();
    return Boolean(u?.agency_id) && (u?.role === "agency_admin" || u?.role === "executive");
  };
  const canSeeParent = () => {
    const u = user();
    return u?.role === "super_admin" || (u?.role === "executive" && !u.agency_id);
  };
  const canSeeNotifications = () => {
    const u = user();
    return Boolean(
      u?.agency_id &&
        (u.role === "agency_admin" || u.role === "approver_host" || u.role === "receptionist"),
    );
  };

  return (
    <View class="flex-1 bg-[#f4f6f9] pt-[env(safe-area-inset-top)] pr-[env(safe-area-inset-right)] pb-[env(safe-area-inset-bottom)] pl-[env(safe-area-inset-left)]">
      {/* Formal Government Header */}
      <View class="bg-[#0f2d52] border-b border-[#1e3a5f] px-4 py-3 sm:px-6">
        <View class="max-w-[1280px] w-full self-center gap-3">
          <View class="flex-row flex-wrap items-center justify-between gap-3">
            <Button
              testID="brand-home-btn"
              onPress={() => navigateTo({ name: "home" })}
              class="gap-0.5 rounded-lg p-1 hover:bg-white/5"
            >
              <Text class="text-[11px] font-semibold tracking-wider text-sky-300">
                {id.app.governmentBanner}
              </Text>
              <Text class="text-xl font-bold text-white">{id.app.title}</Text>
              <Text class="text-sm text-white">{id.app.subtitle}</Text>
            </Button>

            <View class="flex-row flex-wrap items-center gap-2">
              <If when={Boolean(user())}>
                <View class="bg-[#163b6b] border border-sky-400/30 rounded-lg px-3 py-1.5 gap-0.5">
                  <Text class="text-xs font-semibold text-white">
                    {user()?.full_name}
                  </Text>
                  <Text class="text-[11px] text-sky-200">
                    {id.roles[user()?.role ?? ""] ?? user()?.role}
                    {user()?.agency ? ` · ${user()?.agency?.short_name}` : ""}
                  </Text>
                </View>
              </If>

              <If when={canSeeNotifications()}>
                <Button
                  testID="header-notifications-btn"
                  onPress={() => {
                    notificationsOpen.set(true);
                    void loadInAppNotifications();
                  }}
                  class="rounded-lg bg-[#163b6b] border border-sky-400/30 px-3 py-2 hover:bg-[#1c4a85]"
                >
                  <Text class="text-xs font-semibold text-white">
                    {id.nav.notifications}
                    {unreadCount() > 0 ? ` (${unreadCount()})` : ""}
                  </Text>
                </Button>
              </If>

              <If when={Boolean(user())}>
                <Button
                  testID="header-change-pwd-btn"
                  onPress={() => {
                    pwdError.set(null);
                    pwdSuccess.set(null);
                    passwordModalOpen.set(true);
                  }}
                  class="rounded-lg bg-white/10 px-3 py-2 hover:bg-white/20"
                >
                  <Text class="text-xs font-semibold text-white">
                    {id.nav.changePassword}
                  </Text>
                </Button>
                <Button
                  testID="header-logout-btn"
                  onPress={() => void performLogout(true)}
                  class="rounded-lg bg-red-700/90 px-3 py-2 hover:bg-red-700"
                >
                  <Text class="text-xs font-semibold text-white">
                    {id.nav.logout}
                  </Text>
                </Button>
              </If>

              <If when={isNativePlatform()}>
                <Button
                  testID="header-server-settings-btn"
                  onPress={openServerSettingsModal}
                  class="rounded-lg bg-white/10 px-3 py-2 hover:bg-white/20"
                >
                  <Text class="text-xs font-semibold text-white">
                    Pengaturan Server
                  </Text>
                </Button>
              </If>

              <If when={!user() && !props.hideHeaderNav}>
                <Button
                  testID="header-login-btn"
                  onPress={() => navigateTo({ name: "login" })}
                  class="rounded-lg bg-sky-700 border border-sky-400/40 px-3.5 py-2 hover:bg-sky-600"
                >
                  <Text class="text-xs font-semibold text-white">
                    {id.nav.staffLogin}
                  </Text>
                </Button>
              </If>
            </View>
          </View>

          <If when={!props.hideHeaderNav}>
            <View class="flex-row flex-wrap gap-2">
              <NavPill
                testID="nav-public"
                label={id.nav.publicPortal}
                active={routeName() === "home" || routeName() === "agency"}
                onPress={() => navigateTo({ name: "home" })}
              />
              <NavPill
                testID="nav-track"
                label={id.nav.trackVisit}
                active={routeName() === "track"}
                onPress={() => navigateTo({ name: "track", code: "", token: "" })}
              />
              <NavPill
                testID="nav-kiosk"
                label={id.nav.kiosk}
                active={routeName() === "kiosk"}
                onPress={() => navigateTo({ name: "kiosk" })}
              />
              <If when={canSeeReceptionist()}>
                <NavPill
                  testID="nav-receptionist"
                  label={id.nav.lobby}
                  active={routeName() === "receptionist"}
                  onPress={() => navigateTo({ name: "receptionist" })}
                />
              </If>
              <If when={canSeeApprovals()}>
                <NavPill
                  testID="nav-approvals"
                  label={id.nav.approvals}
                  active={routeName() === "approvals"}
                  onPress={() => navigateTo({ name: "approvals" })}
                />
              </If>
              <If when={canSeeAgencyAdmin()}>
                <NavPill
                  testID="nav-admin"
                  label={id.nav.agencyAdmin}
                  active={routeName() === "admin"}
                  onPress={() => navigateTo({ name: "admin" })}
                />
              </If>
              <If when={canSeeParent()}>
                <NavPill
                  testID="nav-parent"
                  label={id.nav.parentPortal}
                  active={routeName() === "parent"}
                  onPress={() => navigateTo({ name: "parent" })}
                />
              </If>
            </View>
          </If>
        </View>
      </View>

      {/* Scrollable Page Body + Footer */}
      <Scroll class="flex-1">
        <View class="w-full max-w-[1280px] self-center px-4 py-5 sm:px-6 gap-5">
          {props.children}
        </View>

        <View class="border-t border-slate-300 bg-white px-4 py-3 sm:px-6 mt-4">
          <View class="max-w-[1280px] w-full self-center flex-row flex-wrap items-center justify-between gap-2">
            <Text class="text-[11px] text-slate-600">{id.app.footerNote}</Text>
            <Text class="text-[11px] font-semibold text-slate-500">
              {id.app.title} · Pemerintah Kota Banjarmasin
            </Text>
          </View>
        </View>
      </Scroll>

      {/* Notifications Modal */}
      <ModalDialog
        open={notificationsOpen()}
        title={id.approver.notificationsTitle}
        subtitle={`${id.approver.unreadLabel}: ${unreadCount()}`}
        onClose={() => notificationsOpen.set(false)}
        footer={
          <AppButton
            label={id.common.refresh}
            variant="secondary"
            size="sm"
            onPress={() => void loadInAppNotifications()}
          />
        }
      >
        <If when={Boolean(notifError())}>
          <AlertBanner tone="danger" message={notifError() ?? ""} />
        </If>
        <If when={notifLoading()}>
          <Text class="text-xs text-slate-500">{id.common.loading}</Text>
        </If>
        <If when={!notifLoading() && notificationsList().length === 0}>
          <EmptyState title="Belum ada notifikasi in-app untuk akun Anda." />
        </If>
        <Each of={notificationsList()}>
          {(item) => {
            const info = () => notificationSummary(item());
            return (
              <View
                class={`rounded-xl border p-3.5 gap-2 ${
                  item().read_at
                    ? "border-slate-200 bg-white"
                    : "border-sky-300 bg-sky-50/70"
                }`}
              >
                <View class="flex-row items-start justify-between gap-2">
                  <Text class="text-sm font-bold text-slate-900 flex-1">
                    {info().title}
                  </Text>
                  <Badge
                    label={item().read_at ? "Dibaca" : "Baru"}
                    tone={item().read_at ? "neutral" : "info"}
                  />
                </View>
                <Text class="text-xs text-slate-700">{info().body}</Text>
                <View class="flex-row items-center justify-between gap-2">
                  <Text class="text-[11px] text-slate-500">
                    {formatDateTimeId(item().created_at)}
                  </Text>
                  <If when={!item().read_at}>
                    <AppButton
                      label={id.approver.markReadAction}
                      variant="secondary"
                      size="sm"
                      onPress={() => void handleMarkRead(item().id)}
                    />
                  </If>
                </View>
              </View>
            );
          }}
        </Each>
      </ModalDialog>

      {/* Change Password Modal */}
      <ModalDialog
        open={passwordModalOpen()}
        title={id.nav.changePassword}
        onClose={() => passwordModalOpen.set(false)}
        footer={
          <>
            <AppButton
              label={id.common.cancel}
              variant="secondary"
              onPress={() => passwordModalOpen.set(false)}
            />
            <AppButton
              label={id.common.save}
              busy={pwdBusy()}
              onPress={() => void handleChangePassword()}
            />
          </>
        }
      >
        <If when={Boolean(pwdError())}>
          <AlertBanner tone="danger" message={pwdError() ?? ""} />
        </If>
        <If when={Boolean(pwdSuccess())}>
          <AlertBanner tone="success" message={pwdSuccess() ?? ""} />
        </If>
        <AppInput
          label="Kata Sandi Saat Ini"
          required
          masked
          value={currentPwd()}
          onChange={(v) => currentPwd.set(v)}
        />
        <AppInput
          label="Kata Sandi Baru"
          required
          masked
          hint="Minimal 8 karakter dengan kombinasi huruf & angka."
          value={newPwd()}
          onChange={(v) => newPwd.set(v)}
        />
        <AppInput
          label="Konfirmasi Kata Sandi Baru"
          required
          masked
          value={confirmPwd()}
          onChange={(v) => confirmPwd.set(v)}
        />
      </ModalDialog>

      <ServerSettingsModal />
    </View>
  );
}

function NavPill(props: {
  label: string;
  active: boolean;
  testID?: string;
  onPress: () => void;
}): JSX.Element {
  return (
    <Button
      testID={props.testID}
      selected={props.active}
      onPress={props.onPress}
      class={
        props.active
          ? "rounded-lg bg-white px-3.5 py-2"
          : "rounded-lg bg-[#163b6b] border border-sky-400/20 px-3.5 py-2 hover:bg-[#1c4a85]"
      }
    >
      <Text
        class={
          props.active
            ? "text-xs font-bold text-[#0f2d52]"
            : "text-xs font-medium text-sky-100"
        }
      >
        {props.label}
      </Text>
    </Button>
  );
}
