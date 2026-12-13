import { Canvas, horizontalSizeClass, Scroll, Text, View, windowSize, type JSX } from "nsh";
import { Button, Checkbox, Dialog, Input, Select, Switch, Tab, Tabs, type SelectItem } from "nsh/base";

import { id } from "../i18n/id";
import { BADGE_TONE_CLASSES, getVisitStatusStyle, type BadgeTone } from "../theme/tokens";

export function isWideViewport(): boolean {
  return horizontalSizeClass() === "regular" || windowSize().width >= 820;
}

export type ButtonVariant =
  | "primary"
  | "secondary"
  | "success"
  | "danger"
  | "warning"
  | "ghost";

const BUTTON_BG: Record<ButtonVariant, string> = {
  primary: "bg-[#0f2d52] border border-[#0f2d52] hover:bg-[#163d6e] active:bg-[#0b223f]",
  secondary: "bg-white border border-slate-300 hover:bg-slate-50 active:bg-slate-100",
  success: "bg-emerald-700 border border-emerald-700 hover:bg-emerald-800 active:bg-emerald-900",
  danger: "bg-red-700 border border-red-700 hover:bg-red-800 active:bg-red-900",
  warning: "bg-amber-800 border border-amber-800 hover:bg-amber-900 active:bg-amber-950",
  ghost: "bg-transparent border border-transparent hover:bg-slate-100 active:bg-slate-200",
};

const BUTTON_TEXT: Record<ButtonVariant, string> = {
  primary: "text-white",
  secondary: "text-slate-800",
  success: "text-white",
  danger: "text-white",
  warning: "text-white",
  ghost: "text-slate-700",
};

export function AppButton(props: {
  label: string;
  variant?: ButtonVariant;
  size?: "sm" | "md" | "kiosk";
  disabled?: boolean;
  busy?: boolean;
  testID?: string;
  class?: string;
  onPress?: () => void;
}): JSX.Element {
  const variant = () => props.variant ?? "primary";
  const sizeClass = () => {
    const s = props.size ?? "md";
    if (s === "sm") return "px-3 py-2 min-h-[44px]";
    if (s === "kiosk") return "px-6 py-4 min-h-[54px]";
    return "px-4 py-2.5 min-h-[44px]";
  };
  const textSize = () => (props.size === "sm" ? "text-xs" : props.size === "kiosk" ? "text-base" : "text-sm");

  return (
    <Button
      testID={props.testID}
      disabled={props.disabled || props.busy}
      busy={props.busy}
      onPress={props.onPress}
      class={`rounded-lg items-center justify-center disabled:opacity-50 ${sizeClass()} ${BUTTON_BG[variant()]} ${props.class ?? ""}`}
    >
      <Text class={`font-semibold ${textSize()} ${BUTTON_TEXT[variant()]}`}>
        {props.busy ? `${props.label}...` : props.label}
      </Text>
    </Button>
  );
}

export function RefreshButton(props: {
  testID?: string;
  busy: boolean;
  onPress: () => void;
}): JSX.Element {
  return (
    <Button
      testID={props.testID}
      accessibilityLabel={id.common.refresh}
      busy={props.busy}
      disabled={props.busy}
      onPress={props.onPress}
      class="w-[44px] h-[44px] items-center justify-center rounded-lg border border-slate-300 bg-white hover:bg-slate-100 disabled:opacity-50"
    >
      <Canvas class="w-[24px] h-[24px]" draw={(ctx) => {
        ctx.strokeStyle = "#0f2d52";
        ctx.lineWidth = 2;
        ctx.lineJoin = "round";
        ctx.lineCap = "round";
        ctx.beginPath();
        ctx.arc(12, 12, 8, 0.3, 1.8 * Math.PI);
        ctx.lineTo(20, 8);
        ctx.lineTo(20, 3);
        ctx.moveTo(20, 8);
        ctx.lineTo(15, 8);
        ctx.stroke();
      }} />
    </Button>
  );
}

export function Card(props: {
  class?: string;
  children?: JSX.Element;
}): JSX.Element {
  return (
    <View class={`bg-white border border-slate-200 rounded-xl p-4 sm:p-5 gap-4 shadow-xs ${props.class ?? ""}`}>
      {props.children}
    </View>
  );
}

export function SectionHeader(props: {
  title: string;
  subtitle?: string;
  right?: JSX.Element;
}): JSX.Element {
  return (
    <View class="flex-row flex-wrap items-start justify-between gap-3 border-b border-slate-200 pb-3">
      <View class="flex-1 min-w-[180px] gap-1">
        <Text class="text-base font-bold text-slate-900">{props.title}</Text>
        <If when={Boolean(props.subtitle)}>
          <Text class="text-xs text-slate-600">{props.subtitle}</Text>
        </If>
      </View>
      <If when={Boolean(props.right)}>
        <View class="max-w-full flex-row flex-wrap items-center gap-2">{props.right}</View>
      </If>
    </View>
  );
}

export function Badge(props: {
  label: string;
  tone?: BadgeTone;
  class?: string;
}): JSX.Element {
  const toneStyle = () => BADGE_TONE_CLASSES[props.tone ?? "neutral"];
  return (
    <View
      class={`rounded-full px-2.5 py-1 self-start ${toneStyle().container} ${props.class ?? ""}`}
    >
      <Text class={`text-xs font-semibold ${toneStyle().text}`}>
        {props.label}
      </Text>
    </View>
  );
}

export function VisitStatusBadge(props: { status: string }): JSX.Element {
  const st = () => getVisitStatusStyle(props.status);
  const label = () => id.visitStatuses[props.status] ?? props.status;
  return (
    <View class={`rounded-full border px-2.5 py-1 self-start ${st().badgeClass}`}>
      <Text class={`text-xs font-semibold ${st().textClass}`}>{label()}</Text>
    </View>
  );
}

export function AlertBanner(props: {
  tone?: BadgeTone;
  title?: string;
  message: string;
  onDismiss?: () => void;
}): JSX.Element {
  const toneStyle = () => BADGE_TONE_CLASSES[props.tone ?? "info"];
  return (
    <View class={`rounded-lg border px-4 py-3 gap-1 ${toneStyle().container}`}>
      <View class="flex-row items-start justify-between gap-3">
        <View class="flex-1 gap-0.5">
          <If when={Boolean(props.title)}>
            <Text class={`text-sm font-bold ${toneStyle().text}`}>
              {props.title}
            </Text>
          </If>
          <Text class={`text-xs leading-5 ${toneStyle().text}`}>
            {props.message}
          </Text>
        </View>
        <If when={Boolean(props.onDismiss)}>
          <Button
            onPress={props.onDismiss}
            accessibilityLabel="Sembunyikan pemberitahuan"
            class="min-w-[44px] min-h-[44px] items-center justify-center rounded hover:bg-black/5"
          >
            <Text class={`text-xs font-bold ${toneStyle().text}`}>×</Text>
          </Button>
        </If>
      </View>
    </View>
  );
}

export function StatCard(props: {
  label: string;
  value: string | number;
  hint?: string;
  tone?: "navy" | "emerald" | "amber" | "sky" | "slate";
}): JSX.Element {
  const accentBar = () => {
    switch (props.tone ?? "navy") {
      case "emerald":
        return "border-l-4 border-l-emerald-700";
      case "amber":
        return "border-l-4 border-l-amber-600";
      case "sky":
        return "border-l-4 border-l-sky-600";
      case "slate":
        return "border-l-4 border-l-slate-500";
      default:
        return "border-l-4 border-l-[#0f2d52]";
    }
  };
  return (
    <View
      class={`flex-1 min-w-[140px] bg-white border border-slate-200 rounded-xl p-4 gap-1 ${accentBar()}`}
    >
      <Text class="text-xs font-semibold text-slate-500">{props.label}</Text>
      <Text class="text-2xl font-bold text-slate-900">{String(props.value)}</Text>
      <If when={Boolean(props.hint)}>
        <Text class="text-[11px] text-slate-500">{props.hint}</Text>
      </If>
    </View>
  );
}

export function EmptyState(props: {
  title: string;
  description?: string;
  action?: JSX.Element;
}): JSX.Element {
  return (
    <View class="rounded-xl border border-dashed border-slate-300 bg-slate-50 p-6 items-center gap-2">
      <Text class="text-sm font-semibold text-slate-800">{props.title}</Text>
      <If when={Boolean(props.description)}>
        <Text class="text-xs text-slate-500 text-center max-w-[440px]">
          {props.description}
        </Text>
      </If>
      <If when={Boolean(props.action)}>
        <View class="pt-1">{props.action}</View>
      </If>
    </View>
  );
}

export function AppInput(props: {
  label?: string;
  required?: boolean;
  value?: string;
  placeholder?: string;
  masked?: boolean;
  multiline?: boolean;
  readonly?: boolean;
  autoFocus?: boolean;
  keyboardType?: "default" | "email-address" | "numeric" | "phone-pad";
  submitBehavior?: "submit" | "blurAndSubmit" | "newline";
  hint?: string;
  error?: string | null;
  testID?: string;
  class?: string;
  inputClass?: string;
  inputRef?: (ref: { focus: () => void; blur: () => void }) => void;
  onChange?: (val: string) => void;
  onSubmit?: (text: string) => void;
}): JSX.Element {
  return (
    <View class={`gap-1.5 ${props.class ?? ""}`}>
      <If when={Boolean(props.label)}>
        <View class="flex-row items-center gap-1">
          <Text class="shrink text-xs font-semibold text-slate-700">{props.label}</Text>
          <If when={Boolean(props.required)}>
            <Text class="text-xs font-bold text-red-700">*</Text>
          </If>
        </View>
      </If>
      <Input
        ref={props.inputRef}
        testID={props.testID}
        accessibilityLabel={props.label}
        value={props.value ?? ""}
        placeholder={props.placeholder}
        masked={props.masked}
        multiline={props.multiline}
        readonly={props.readonly}
        autoFocus={props.autoFocus}
        keyboardType={props.keyboardType}
        submitBehavior={props.submitBehavior}
        onChange={(e) => props.onChange?.(e.value)}
        onSubmit={(e) => props.onSubmit?.(e.text)}
        class={`w-full rounded-lg border px-3 py-2.5 text-sm text-slate-900 bg-white ${
          props.error ? "border-red-500 bg-red-50/30" : "border-slate-300 focus:border-[#0f2d52]"
        } ${props.multiline ? "min-h-[84px]" : "min-h-[44px]"} ${props.inputClass ?? ""}`}
      />
      <If when={Boolean(props.error)}>
        <Text class="text-xs text-red-700">{props.error}</Text>
      </If>
      <If when={Boolean(props.hint) && !props.error}>
        <Text class="text-[11px] text-slate-500">{props.hint}</Text>
      </If>
    </View>
  );
}

export function AppSelect(props: {
  label?: string;
  required?: boolean;
  items: SelectItem[];
  value: string | null;
  placeholder?: string;
  searchable?: boolean;
  cleanable?: boolean;
  disabled?: boolean;
  error?: string | null;
  testID?: string;
  class?: string;
  onChange: (value: string | null) => void;
}): JSX.Element {
  const selectedTitle = () => {
    if (!props.value) return null;
    return props.items.find((it) => it.value === props.value)?.title ?? null;
  };

  return (
    <View class={`gap-1.5 ${props.class ?? ""}`}>
      <If when={Boolean(props.label)}>
        <View class="flex-row items-center gap-1">
          <Text class="shrink text-xs font-semibold text-slate-700">{props.label}</Text>
          <If when={Boolean(props.required)}>
            <Text class="text-xs font-bold text-red-700">*</Text>
          </If>
        </View>
      </If>
      <Select
        testID={props.testID}
        accessibilityLabel={props.label ?? props.placeholder}
        items={props.items}
        value={props.value}
        placeholder={props.placeholder ?? "Pilih opsi"}
        searchable={props.searchable}
        cleanable={props.cleanable}
        disabled={props.disabled}
        onChange={(e) => props.onChange(e.value)}
        popupClass="bg-white border border-slate-300 rounded-xl shadow-lg p-1.5 max-h-[300px]"
        listClass="gap-0.5"
        searchClass="border border-slate-300 rounded-lg px-3 py-2 text-sm text-slate-900 mb-1.5 bg-slate-50"
        itemClass="min-h-[44px] px-3 py-2 rounded-lg text-sm text-slate-800 focus:bg-[#e8edf4] selected:bg-[#0f2d52] selected:text-white disabled:opacity-40"
        clearButtonClass="min-w-[44px] min-h-[44px] items-center justify-center text-slate-600 hover:text-slate-800"
        clearButton={<Text class="text-xs font-bold text-slate-500">×</Text>}
        empty={
          <Text class="px-3 py-2 text-xs text-slate-500">
            Tidak ada pilihan yang cocok.
          </Text>
        }
        trigger={
          <View
            class={`w-full min-h-[44px] rounded-lg border px-3 py-2.5 bg-white flex-row items-center justify-between gap-2 ${
              props.error ? "border-red-500" : "border-slate-300"
            } ${props.disabled ? "opacity-50" : ""}`}
          >
            <Text
              class={`flex-1 text-sm ${
                selectedTitle() ? "text-slate-900 font-medium" : "text-slate-600"
              }`}
            >
              {selectedTitle() ?? props.placeholder ?? "Pilih opsi"}
            </Text>
            <Text class="text-xs text-slate-500">▾</Text>
          </View>
        }
      />
      <If when={Boolean(props.error)}>
        <Text class="text-xs text-red-700">{props.error}</Text>
      </If>
    </View>
  );
}

export function AppCheckbox(props: {
  checked: boolean;
  label: string;
  disabled?: boolean;
  invalid?: boolean;
  testID?: string;
  onChange: (checked: boolean) => void;
}): JSX.Element {
  return (
    <Checkbox
      testID={props.testID}
      checked={props.checked}
      disabled={props.disabled}
      invalid={props.invalid}
      onChange={(e) => props.onChange(e.checked)}
      class="min-h-[44px] flex-row items-center gap-2.5 disabled:opacity-50"
      indicatorClass="w-5 h-5 mt-0.5 rounded border border-slate-400 bg-white checked:bg-[#0f2d52] checked:border-[#0f2d52] items-center justify-center"
      indicator={
        <If when={props.checked}>
          <Text class="text-xs font-bold text-white">✓</Text>
        </If>
      }
    >
      <Text class="flex-1 text-xs leading-5 text-slate-800">{props.label}</Text>
    </Checkbox>
  );
}

export function AppSwitch(props: {
  checked: boolean;
  label: string;
  disabled?: boolean;
  testID?: string;
  onChange: (checked: boolean) => void;
}): JSX.Element {
  return (
    <Switch
      testID={props.testID}
      checked={props.checked}
      disabled={props.disabled}
      onChange={(e) => props.onChange(e.checked)}
      class="min-h-[44px] flex-row items-center gap-2.5 disabled:opacity-50"
      trackClass="w-10 h-6 rounded-full bg-slate-300 checked:bg-emerald-700 p-0.5 justify-center"
      thumbClass="w-5 h-5 rounded-full bg-white shadow-xs checked:translate-x-4 transition-transform"
    >
      <Text class="shrink text-xs font-medium text-slate-800">{props.label}</Text>
    </Switch>
  );
}

export function SegmentTabs(props: {
  tabs: Array<{ key: string; label: string; testID?: string }>;
  activeKey: string;
  onSelect: (key: string) => void;
}): JSX.Element {
  return (
    <Tabs
      orientation="horizontal"
      class="w-full min-w-0 flex-row flex-wrap gap-1.5 bg-slate-100 border border-slate-200 rounded-xl p-1"
      indicatorClass="hidden"
    >
      <Each of={props.tabs}>
        {(tab) => (
          <Tab
            testID={tab().testID}
            selected={props.activeKey === tab().key}
            onPress={() => props.onSelect(tab().key)}
            class={`group min-h-[44px] px-3.5 py-2 rounded-lg items-center justify-center ${props.activeKey === tab().key ? "bg-[#0f2d52]" : "hover:bg-slate-200"}`}
          >
            <Text
              class={
                props.activeKey === tab().key
                  ? "text-xs font-semibold text-white"
                  : "text-xs font-semibold text-slate-700"
              }
            >
              {tab().label}
            </Text>
          </Tab>
        )}
      </Each>
    </Tabs>
  );
}

export function ModalDialog(props: {
  open: boolean;
  title: string;
  subtitle?: string;
  maxWidthClass?: string;
  onClose: () => void;
  children?: JSX.Element;
  footer?: JSX.Element;
}): JSX.Element {
  return (
    <Dialog
      open={props.open}
      closeOnEscape
      closeOnBackdropPress
      onOpenChange={(ev) => {
        if (!ev.open) props.onClose();
      }}
      backdropClass="bg-slate-900/60"
      class={`m-auto w-[92%] ${props.maxWidthClass ?? "max-w-[620px]"} bg-white border border-slate-300 rounded-2xl shadow-2xl overflow-hidden max-h-[90%]`}
    >
      <View class="flex-row items-start justify-between gap-3 bg-[#0f2d52] px-5 py-4">
        <View class="flex-1 gap-0.5">
          <Text class="text-base font-bold text-white">{props.title}</Text>
          <If when={Boolean(props.subtitle)}>
            <Text class="text-xs text-sky-200">{props.subtitle}</Text>
          </If>
        </View>
        <Button
          onPress={props.onClose}
          accessibilityLabel={id.common.close}
          class="min-w-[44px] min-h-[44px] items-center justify-center rounded-lg bg-white/10 hover:bg-white/20"
        >
          <Text class="text-sm font-bold text-white">×</Text>
        </Button>
      </View>
      <Scroll class="max-h-[540px] p-5">
        <View class="gap-4">{props.children}</View>
      </Scroll>
      <If when={Boolean(props.footer)}>
        <View class="flex-row flex-wrap items-center justify-end gap-2 border-t border-slate-200 bg-slate-50 px-5 py-3">
          {props.footer}
        </View>
      </If>
    </Dialog>
  );
}
