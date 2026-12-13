import { cleanup, mount, signal, Text, untracked, View } from "nsh";
import { Head } from "nsh/web";

import { AlertBanner, AppButton, AppShellFallback } from "./src/components/AppHelpers";
import { AppShell } from "./src/components/AppShell";
import { id } from "./src/i18n/id";
import { AgencyAdminPage } from "./src/pages/AgencyAdminPage";
import { AgencyVisitFormPage } from "./src/pages/AgencyVisitFormPage";
import { ApproverQueuePage } from "./src/pages/ApproverQueuePage";
import { KioskPage } from "./src/pages/KioskPage";
import { LoginPage } from "./src/pages/LoginPage";
import { ParentPortalPage } from "./src/pages/ParentPortalPage";
import { PublicDirectoryPage } from "./src/pages/PublicDirectoryPage";
import { ReceptionistPage } from "./src/pages/ReceptionistPage";
import { TrackingTicketPage } from "./src/pages/TrackingTicketPage";
import { setupNativeBridge } from "./src/platform/nativeBridge";
import {
  initServerConfig,
  serverSettingsModalOpen,
} from "./src/platform/serverConfig";
import { currentRoute, initRouterListener, navigateTo } from "./src/router";
import { authReady, bootstrapSession, currentUser } from "./src/state/session";

function pageTitleForRoute(): string {
  const route = currentRoute();
  switch (route.name) {
    case "home":
      return `${id.app.title} — ${id.nav.publicPortal}`;
    case "agency":
      return `${id.visitForm.pageTitle} (${route.slug}) — ${id.app.title}`;
    case "track":
      return `${id.tracking.pageTitle} — ${id.app.title}`;
    case "kiosk":
      return `${id.kiosk.title} — ${id.app.title}`;
    case "login":
      return `${id.nav.staffLogin} — ${id.app.title}`;
    case "receptionist":
      return `${id.receptionist.title} — ${id.app.title}`;
    case "approvals":
      return `${id.approver.title} — ${id.app.title}`;
    case "admin":
      return `${id.admin.title} — ${id.app.title}`;
    case "parent":
      return `${id.parent.title} — ${id.app.title}`;
  }
}

export function App() {
  untracked(() => {
    initRouterListener();
    const stopNativeBridge = setupNativeBridge({
      onOpenServerSettings: () => serverSettingsModalOpen.set(true),
      onNavigate: (target) => navigateTo(target),
    });
    cleanup(stopNativeBridge);
    void initServerConfig().finally(() => {
      void bootstrapSession();
    });
  });

  const kioskLocked = signal(false);
  const route = () => currentRoute();
  const routeName = () => route().name;
  const agencySlug = () => {
    const r = route();
    return r.name === "agency" ? r.slug : null;
  };
  const trackParams = () => {
    const r = route();
    return r.name === "track" ? { code: r.code, token: r.token } : null;
  };

  const needsStaffLogin = () => {
    const name = routeName();
    return (
      name === "receptionist" ||
      name === "approvals" ||
      name === "admin" ||
      name === "parent"
    );
  };

  return (
    <View class="flex-1 bg-[#f4f6f9]">
      <Head
        title={pageTitleForRoute()}
        description={id.app.subtitle}
        lang="id"
      />
      <AppShell hideHeaderNav={routeName() === "kiosk" && !kioskLocked()}>
        <If when={routeName() === "home"}>
          <PublicDirectoryPage />
        </If>

        <If when={agencySlug()}>
          {(slug) => <AgencyVisitFormPage slug={slug()} />}
        </If>

        <If when={trackParams()}>
          {(params) => (
            <TrackingTicketPage
              initialCode={params().code}
              initialToken={params().token}
            />
          )}
        </If>

        <If when={routeName() === "kiosk"}>
          <KioskPage onLockedChange={(locked) => kioskLocked.set(locked)} />
        </If>

        <If when={routeName() === "login"}>
          <LoginPage />
        </If>

        <If when={needsStaffLogin() && !authReady()}>
          <AppShellFallback />
        </If>

        <If when={needsStaffLogin() && authReady() && !currentUser()}>
          <AlertBanner
            tone="warning"
            title="Autentikasi Diperlukan"
            message="Silakan masuk dengan akun pegawai instansi Anda terlebih dahulu untuk membuka panel ini."
          />
          <AppButton
            testID="guard-goto-login-btn"
            label={id.nav.staffLogin}
            class="self-start"
            onPress={() => navigateTo({ name: "login" })}
          />
        </If>

        <If when={routeName() === "receptionist" && authReady() && Boolean(currentUser())}>
          <ReceptionistPage />
        </If>

        <If when={routeName() === "approvals" && authReady() && Boolean(currentUser())}>
          <ApproverQueuePage />
        </If>

        <If when={routeName() === "admin" && authReady() && Boolean(currentUser())}>
          <AgencyAdminPage />
        </If>

        <If when={routeName() === "parent" && authReady() && Boolean(currentUser())}>
          <ParentPortalPage />
        </If>
      </AppShell>
    </View>
  );
}

mount(App);
