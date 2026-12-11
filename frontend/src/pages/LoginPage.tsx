import { signal, Text, View, type JSX } from "nsh";

import { ApiError, loginStaff } from "../api/client";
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
import { navigateTo } from "../router";
import { defaultRouteForRole, setAuthenticatedUser } from "../state/session";

export function LoginPage(): JSX.Element {
  const email = signal("");
  const password = signal("");
  const remember = signal(false);
  const busy = signal(false);
  const error = signal<string | null>(null);

  async function handleLogin(): Promise<void> {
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
    <View class="flex-row flex-wrap items-start gap-5">
      <Card class="flex-1 min-w-[300px] max-w-[520px]">
        <SectionHeader
          title={id.auth.loginTitle}
          subtitle={id.auth.loginSubtitle}
        />
        <If when={Boolean(error())}>
          <AlertBanner tone="danger" message={error() ?? ""} />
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
      </Card>

      <Card class="flex-1 min-w-[280px]">
        <SectionHeader
          title={id.auth.rbacGuideTitle}
          subtitle="Setiap akun terikat pada peran dan ruang lingkup OPD yang terisolasi di basis data."
        />
        <RoleRow
          role={id.roles.receptionist!}
          desc="Verifikasi QR Tiket Kunjungan di lobi, check-in (jumlah hadir & Kartu Tamu), pendaftaran cepat Tamu Langsung, dan check-out 1 klik."
        />
        <RoleRow
          role={id.roles.approver_host!}
          desc="Tinjau antrean permohonan Unit Kerja / OPD, unduh lampiran surat, Setujui, Tolak (beralasan), Jadwalkan Ulang, atau Alihkan."
        />
        <RoleRow
          role={id.roles.agency_admin!}
          desc="Kelola Unit Kerja, Lokasi + PIN Kiosk, Pegawai OPD, Pengaturan & Kop OPD, ekspor laporan, serta buka PII lengkap ber-Audit Log."
        />
        <RoleRow
          role={id.roles.executive!}
          desc="Memantau ringkasan statistik dan laporan eksekutif tanpa akses ke data identitas pribadi (PII) mentah."
        />
        <RoleRow
          role={id.roles.super_admin!}
          desc="Mengelola daftar OPD pada Portal Induk, membuat Admin awal OPD, meninjau agregat lintas OPD, serta mengaudit log global."
        />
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
