import type { OperatingHoursJson } from "../api/types";

const DAY_NAMES_ID = [
  "Minggu",
  "Senin",
  "Selasa",
  "Rabu",
  "Kamis",
  "Jumat",
  "Sabtu",
];

const MONTH_NAMES_ID = [
  "Jan",
  "Feb",
  "Mar",
  "Apr",
  "Mei",
  "Jun",
  "Jul",
  "Agu",
  "Sep",
  "Okt",
  "Nov",
  "Des",
];

const DAY_KEY_LABELS: Array<{ key: string; label: string }> = [
  { key: "mon", label: "Senin" },
  { key: "tue", label: "Selasa" },
  { key: "wed", label: "Rabu" },
  { key: "thu", label: "Kamis" },
  { key: "fri", label: "Jumat" },
  { key: "sat", label: "Sabtu" },
  { key: "sun", label: "Minggu" },
];

function pad2(n: number): string {
  return n < 10 ? `0${n}` : String(n);
}

/** Format an ISO-8601 timestamp into readable Indonesian time in the device or WIB offset. */
export function formatDateTimeId(iso: string | null | undefined): string {
  if (!iso) return "-";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  const dayName = DAY_NAMES_ID[d.getDay()] ?? "";
  const monthName = MONTH_NAMES_ID[d.getMonth()] ?? "";
  return `${dayName}, ${d.getDate()} ${monthName} ${d.getFullYear()} ${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
}

export function formatTimeRangeId(
  startIso: string | null | undefined,
  endIso: string | null | undefined,
): string {
  if (!startIso && !endIso) return "-";
  if (!startIso) return formatDateTimeId(endIso);
  const start = new Date(startIso);
  if (Number.isNaN(start.getTime())) return startIso;
  const startStr = formatDateTimeId(startIso);
  if (!endIso) return startStr;
  const end = new Date(endIso);
  if (Number.isNaN(end.getTime())) return startStr;
  const sameDay =
    start.getFullYear() === end.getFullYear() &&
    start.getMonth() === end.getMonth() &&
    start.getDate() === end.getDate();
  if (sameDay) {
    return `${startStr} – ${pad2(end.getHours())}:${pad2(end.getMinutes())}`;
  }
  return `${startStr} – ${formatDateTimeId(endIso)}`;
}

export function todayIsoDate(): string {
  const now = new Date();
  return `${now.getFullYear()}-${pad2(now.getMonth() + 1)}-${pad2(now.getDate())}`;
}

/** Combine `YYYY-MM-DD`, `HH:MM`, and timezone offset string (`+07:00`, `+08:00`, `+09:00`) into RFC3339. */
export function buildRfc3339(
  dateStr: string,
  timeStr: string,
  timezoneName?: string,
): string | null {
  const d = dateStr.trim();
  const t = timeStr.trim();
  if (!/^\d{4}-\d{2}-\d{2}$/.test(d)) return null;
  if (!/^\d{2}:\d{2}(:\d{2})?$/.test(t)) return null;
  const hhmmss = t.length === 5 ? `${t}:00` : t;
  const offset = timezoneToOffset(timezoneName);
  return `${d}T${hhmmss}${offset}`;
}

export function timezoneToOffset(tz?: string): string {
  if (tz === "Asia/Makassar") return "+08:00";
  if (tz === "Asia/Jayapura") return "+09:00";
  return "+07:00";
}

export function summarizeOperatingHours(
  hours: OperatingHoursJson | null | undefined,
): string[] {
  const days = hours?.days;
  if (!days || typeof days !== "object") {
    return ["Senin – Jumat: 08:00 – 16:00 WIB"];
  }
  const rows: string[] = [];
  for (const item of DAY_KEY_LABELS) {
    const slot = days[item.key];
    if (slot?.open && slot?.close) {
      rows.push(`${item.label}: ${slot.open} – ${slot.close}`);
    }
  }
  return rows.length > 0 ? rows : ["Senin – Jumat: 08:00 – 16:00 WIB"];
}

export function splitIsoToDateAndTime(iso: string | null | undefined): {
  date: string;
  time: string;
} {
  if (!iso) return { date: todayIsoDate(), time: "09:00" };
  const m = iso.match(/^(\d{4}-\d{2}-\d{2})T(\d{2}:\d{2})/);
  if (m) {
    return { date: m[1]!, time: m[2]! };
  }
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return { date: todayIsoDate(), time: "09:00" };
  return {
    date: `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}`,
    time: `${pad2(d.getHours())}:${pad2(d.getMinutes())}`,
  };
}
