import { locale, tr } from "./i18n";
/** "YYYY-MM-DDTHH:MM:SS" in local time (chrono NaiveDateTime). */
export function localNow(d = new Date()): string {
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
}

/** "HH:MM:SS" → localized short time. */
export function formatTime(t: string): string {
  const [h, m] = t.split(":").map(Number);
  const d = new Date();
  d.setHours(h, m, 0, 0);
  return d.toLocaleTimeString(locale, { hour: "numeric", minute: "2-digit" });
}

/** <input type="time"> value ("HH:MM") ⇄ chrono time ("HH:MM:SS"). */
export const toTimeInput = (t: string) => t.slice(0, 5);
export const fromTimeInput = (v: string) => (v.length === 5 ? `${v}:00` : v);
/** <input type="datetime-local"> value ⇄ chrono naive datetime. */
export const toDateTimeInput = (t: string) => t.slice(0, 16);
export const fromDateTimeInput = (v: string) => (v.length === 16 ? `${v}:00` : v);

export function formatDateTime(iso: string | null | undefined): string {
  if (!iso) return "—";
  return new Date(iso).toLocaleString(locale, { dateStyle: "medium", timeStyle: "short" });
}

export function formatClock(iso: string): string {
  return new Date(iso).toLocaleTimeString(locale, { hour: "numeric", minute: "2-digit" });
}

/** "YYYY-MM-DD" → localized day. */
export function formatDay(day: string, withYear = true): string {
  const [y, m, d] = day.split("-").map(Number);
  return new Date(y, m - 1, d).toLocaleDateString(locale, { day: "numeric", month: "short", year: withYear ? "numeric" : undefined });
}

const rtf = new Intl.RelativeTimeFormat(locale, { numeric: "auto" });

export function relative(iso: string | null | undefined, now = Date.now()): string {
  if (!iso) return "—";
  const diff = new Date(iso).getTime() - now;
  const abs = Math.abs(diff);
  if (abs < 45_000) return diff > 0 ? tr("in a moment") : tr("just now");
  if (abs < 3_600_000) return rtf.format(Math.round(diff / 60_000), "minute");
  if (abs < 86_400_000) return rtf.format(Math.round(diff / 3_600_000), "hour");
  if (abs < 7 * 86_400_000) return rtf.format(Math.round(diff / 86_400_000), "day");
  return formatDateTime(iso);
}

export function duration(ms: number | null | undefined): string {
  if (ms === null || ms === undefined) return "—";
  if (ms < 1000) return tr("{0} ms", ms);
  const s = ms / 1000;
  if (s < 60) return tr("{0} s", s.toFixed(s < 10 ? 1 : 0));
  const m = Math.floor(s / 60);
  const rest = Math.round(s % 60);
  if (m < 60) return tr("{0} min {1} s", m, rest);
  return tr("{0} h {1} min", Math.floor(m / 60), m % 60);
}

export function isToday(iso: string): boolean {
  const d = new Date(iso);
  const n = new Date();
  return d.getFullYear() === n.getFullYear() && d.getMonth() === n.getMonth() && d.getDate() === n.getDate();
}

/** What started a run, as the engine names it. */
const SOURCES: Record<string, string> = {
  schedule: tr("schedule"),
  missed: tr("missed schedule"),
  manual: tr("you"),
  "quick action": tr("quick action"),
  hotkey: tr("keyboard shortcut"),
  "process started": tr("an app starting"),
  "process exited": tr("an app closing"),
  "file changed": tr("a file change"),
  "system condition": tr("a system condition"),
  network: tr("the network"),
  power: tr("the power source"),
  "drive connected": tr("a drive being connected"),
  "drive removed": tr("a drive being removed"),
};
export const sourceLabel = (source: string) => SOURCES[source] ?? source;
