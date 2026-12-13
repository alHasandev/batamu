import { signal, Text, untracked, View, type JSX } from "nsh";

import { Button, Collapsible } from "nsh/base";

import {
  ApiError,
  getSsoProviders,
  loginStaff,
  navigateToSsoRedirect,
  ssoBanjarmasinPintarUrl,
} from "../api/client";
import type { SsoProviderStatus } from "../api/types";
import { refreshUnreadBadge } from "../components/AppShell";
import {
  AlertBanner,
  AppButton,
  AppCheckbox,
  AppInput,
  Card,
  SectionHeader,
} from "../components/ui";
import { id } from "../i18n/id";
import { currentRoute, navigateTo } from "../router";
import { defaultRouteForRole, setAuthenticatedUser } from "../state/session";

export function LoginPage(): JSX.Element {
  const rolesOpen = signal(false);
  const email = signal("");
  const password = signal("");
  const remember = signal(false);
  const busy = signal(false);
  const ssoBusy = signal(false);
  const ssoProvider = signal<SsoProviderStatus | null>(null);
  const error = signal<string | null>(null);

  untracked(() => {
    void getSsoProviders()
      .then((res) => {
        ssoProvider.set(res.banjarmasin_pintar);
      })
      .catch(() => null);
  });

  function ssoRouteErrorMessage(): string | null {
    const route = currentRoute();
    if (route.name !== "login" || !route.ssoError) {
      return null;
    }
    return (
      id.auth.ssoErrors[route.ssoError] ??
      "Autentikasi SSO Banjarmasin Pintar gagal diselesaikan."
    );
  }

  async function handleSsoLogin(): Promise<void> {
    error.set(null);
    ssoBusy.set(true);
    try {
      const url = ssoBanjarmasinPintarUrl("staff_login", {
        returnTo: "/masuk",
      });
      await navigateToSsoRedirect(url);
    } catch {
      error.set("Tidak dapat membuka layanan SSO Banjarmasin Pintar.");
    } finally {
      ssoBusy.set(false);
    }
  }

  async function handleLogin(): Promise<void> {
    if (busy()) return;
    error.set(null);
    if (!email().trim() || !password()) {
      error.set("Email dan kata sandi wajib diisi.");
      return;
    }
    busy.set(true);
    try {
      const user = await loginStaff({
        email: email().trim(),
        password: password(),
        remember: remember(),
      });
      setAuthenticatedUser(user);
      void refreshUnreadBadge();
      navigateTo(defaultRouteForRole(user.role));
    } catch (err) {
      error.set(
        err instanceof ApiError
          ? err.firstError()
          : "Gagal masuk. Periksa kembali kredensial Anda.",
      );
    } finally {
      busy.set(false);
    }
  }

  return (
    <View class="w-full max-w-[520px] self-center gap-4">
      <Card class="w-full">
        <SectionHeader
          title={id.auth.loginTitle}
          subtitle={id.auth.loginSubtitle}
        />
        <If when={Boolean(error() || ssoRouteErrorMessage())}>
          <AlertBanner tone="danger" message={error() ?? ssoRouteErrorMessage() ?? ""} />
        </If>
        <AppInput
          testID="login-email-input"
          label={id.auth.emailLabel}
          required
          keyboardType="email-address"
          value={email()}
          placeholder="nama.pegawai@opd.go.id"
          onChange={(v) => email.set(v)}
        />
        <AppInput
          testID="login-password-input"
          label={id.auth.passwordLabel}
          required
          masked
          value={password()}
          placeholder="Masukkan kata sandi"
          onChange={(v) => password.set(v)}
          onSubmit={() => void handleLogin()}
        />
        <AppCheckbox
          testID="login-remember-checkbox"
          checked={remember()}
          label={id.auth.rememberLabel}
          onChange={(v) => remember.set(v)}
        />
        <AppButton
          testID="login-submit-btn"
          label={id.auth.submitLogin}
          busy={busy()}
          onPress={() => void handleLogin()}
        />
        <If when={Boolean(ssoProvider()?.enabled)}>
          <View class="pt-3 mt-1 border-t border-slate-200 gap-2">
            <Text class="text-xs text-slate-600">
              Atau gunakan akun ASN / Pegawai Pemerintah Kota:
            </Text>
            <AppButton
              testID="login-sso-bp-btn"
              label={`${id.auth.ssoButtonPrefix} ${ssoProvider()?.provider_name ?? "Banjarmasin Pintar"}`}
              variant="secondary"
              busy={ssoBusy()}
              onPress={() => void handleSsoLogin()}
            />
          </View>
        </If>
      </Card>

      <Card class="w-full">
        <Collapsible
          open={rolesOpen()}
          content={
            <View class="gap-2 pt-2">
              <RoleRow
                role={id.roles.receptionist!}
                desc="Melayani kedatangan dan kepulangan tamu."
              />
              <RoleRow
                role={id.roles.approver_host!}
                desc="Meninjau dan menanggapi permohonan kunjungan."
              />
              <RoleRow
                role={id.roles.agency_admin!}
                desc="Mengelola layanan dan laporan OPD."
              />
              <RoleRow
                role={id.roles.executive!}
                desc="Memantau statistik dan laporan kunjungan."
              />
              <RoleRow
                role={id.roles.super_admin!}
                desc="Mengelola portal dan daftar OPD."
              />
            </View>
          }
        >
          <Button
            testID="login-role-toggle"
            accessibilityLabel={id.auth.rbacGuideTitle}
            expanded={rolesOpen()}
            onPress={() => rolesOpen.set(!rolesOpen())}
            class="min-h-[44px] flex-row items-center justify-between gap-2"
          >
            <Text class="flex-1 text-base font-bold text-slate-900">{id.auth.rbacGuideTitle}</Text>
            <Text class="text-sm text-slate-600">{rolesOpen() ? "▴" : "▾"}</Text>
          </Button>
        </Collapsible>
      </Card>
    </View>
  );
}

function RoleRow(props: { role: string; desc: string }): JSX.Element {
  return (
    <View class="rounded-lg bg-slate-50 border border-slate-200 p-3 gap-0.5">
      <Text class="text-xs font-bold text-[#0f2d52]">{props.role}</Text>
      <Text class="text-xs text-slate-600 leading-5">{props.desc}</Text>
    </View>
  );
}
