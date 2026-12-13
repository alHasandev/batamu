export type BadgeTone =
  | "neutral"
  | "info"
  | "success"
  | "warning"
  | "danger"
  | "accent";

export interface StatusStyle {
  badgeClass: string;
  textClass: string;
  tone: BadgeTone;
}

export const VISIT_STATUS_STYLES: Record<string, StatusStyle> = {
  submitted: {
    badgeClass: "bg-sky-50 border-sky-300",
    textClass: "text-sky-900",
    tone: "info",
  },
  approved: {
    badgeClass: "bg-emerald-50 border-emerald-300",
    textClass: "text-emerald-900",
    tone: "success",
  },
  rescheduled: {
    badgeClass: "bg-amber-50 border-amber-300",
    textClass: "text-amber-900",
    tone: "warning",
  },
  checked_in: {
    badgeClass: "bg-indigo-50 border-indigo-300",
    textClass: "text-indigo-900",
    tone: "accent",
  },
  checked_out: {
    badgeClass: "bg-slate-100 border-slate-300",
    textClass: "text-slate-800",
    tone: "neutral",
  },
  rejected: {
    badgeClass: "bg-red-50 border-red-300",
    textClass: "text-red-900",
    tone: "danger",
  },
  cancelled: {
    badgeClass: "bg-slate-100 border-slate-300",
    textClass: "text-slate-600",
    tone: "neutral",
  },
  expired: {
    badgeClass: "bg-orange-50 border-orange-300",
    textClass: "text-orange-900",
    tone: "warning",
  },
  auto_closed_unreported: {
    badgeClass: "bg-amber-100 border-amber-400",
    textClass: "text-amber-950",
    tone: "warning",
  },
};

export function getVisitStatusStyle(status: string): StatusStyle {
  return (
    VISIT_STATUS_STYLES[status] ?? {
      badgeClass: "bg-slate-100 border-slate-300",
      textClass: "text-slate-800",
      tone: "neutral",
    }
  );
}

export const BADGE_TONE_CLASSES: Record<
  BadgeTone,
  { container: string; text: string }
> = {
  neutral: {
    container: "bg-slate-100 border border-slate-300",
    text: "text-slate-800",
  },
  info: {
    container: "bg-sky-50 border border-sky-300",
    text: "text-sky-900",
  },
  success: {
    container: "bg-emerald-50 border border-emerald-300",
    text: "text-emerald-900",
  },
  warning: {
    container: "bg-amber-50 border border-amber-300",
    text: "text-amber-900",
  },
  danger: {
    container: "bg-red-50 border border-red-300",
    text: "text-red-900",
  },
  accent: {
    container: "bg-indigo-50 border border-indigo-300",
    text: "text-indigo-900",
  },
};

export const THEME_CLASSES = {
  pageBg: "bg-[#f4f6f9]",
  headerBg: "bg-[#0f2d52]",
  headerBorder: "border-[#1e3a5f]",
  card: "bg-white border border-slate-200 rounded-xl shadow-xs",
  subCard: "bg-slate-50 border border-slate-200 rounded-lg",
  inputBox:
    "bg-white border border-slate-300 rounded-lg min-h-[44px] px-3 py-2.5 text-sm text-slate-900 focus:border-[#0f2d52]",
  inputErrorBox:
    "bg-red-50/40 border border-red-400 rounded-lg min-h-[44px] px-3 py-2.5 text-sm text-slate-900",
  label: "text-xs font-semibold text-slate-700",
  sectionTitle: "text-lg font-bold text-slate-900",
  sectionSubtitle: "text-sm text-slate-600",
} as const;
