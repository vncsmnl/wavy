import enMessages from "../../locales/en/messages.json";
import enUi from "../../locales/en/ui.json";
import ptBrMessages from "../../locales/pt-BR/messages.json";
import ptBrUi from "../../locales/pt-BR/ui.json";
import type { Day, ErrorCode, Locale, Snapshot } from "./contract";

type Catalogue = Record<string, string>;

const UI_CATALOGUES: Record<Locale, Catalogue> = {
  en: enUi,
  "pt-BR": ptBrUi,
};

const MESSAGE_CATALOGUES: Record<Locale, Catalogue> = {
  en: enMessages,
  "pt-BR": ptBrMessages,
};

const fallbackMessages: Record<Locale, Catalogue> = {
  en: {},
  "pt-BR": {},
};

/** Used only by the dev/mock module so scenes stay readable if messages.json is incomplete. */
export function registerFallbackMessages(map: Record<Locale, Catalogue>): void {
  Object.assign(fallbackMessages.en, map.en);
  Object.assign(fallbackMessages["pt-BR"], map["pt-BR"]);
}

function interpolate(template: string, params?: Record<string, string | number>): string {
  if (!params) return template;
  return template.replace(/\{(\w+)\}/g, (_match, name: string) => {
    const value = params[name];
    return value === undefined ? `{${name}}` : String(value);
  });
}

export function t(
  locale: Locale,
  key: string,
  params?: Record<string, string | number>,
): string {
  const cat = UI_CATALOGUES[locale];
  const raw = cat[key] ?? UI_CATALOGUES.en[key] ?? "";
  return interpolate(raw, params);
}

/**
 * Resolves pluralized keys (`baseKey.zero`, `.one`, `.other`).
 * Checks `.zero` explicitly because Intl.PluralRules("pt-BR").select(0) returns "one".
 */
export function plural(
  locale: Locale,
  baseKey: string,
  count: number,
  params?: Record<string, string | number>,
): string {
  const cat = UI_CATALOGUES[locale];
  const merged = { count: formatNumber(locale, count), ...params };
  if (count === 0) {
    const zeroKey = `${baseKey}.zero`;
    if (cat[zeroKey] !== undefined || UI_CATALOGUES.en[zeroKey] !== undefined) {
      return t(locale, zeroKey, merged);
    }
  }
  const rule = new Intl.PluralRules(locale).select(count);
  const candidate = `${baseKey}.${rule}`;
  if (cat[candidate] !== undefined || UI_CATALOGUES.en[candidate] !== undefined) {
    return t(locale, candidate, merged);
  }
  return t(locale, `${baseKey}.other`, merged);
}

export function msg(locale: Locale, key: string, fallback = ""): string {
  const primary = MESSAGE_CATALOGUES[locale][key];
  if (primary !== undefined && primary !== "") return primary;
  const enPrimary = MESSAGE_CATALOGUES.en[key];
  if (enPrimary !== undefined && enPrimary !== "") return enPrimary;
  const devFallback = fallbackMessages[locale][key] ?? fallbackMessages.en[key];
  if (devFallback !== undefined && devFallback !== "") return devFallback;
  return fallback;
}

const KNOWN_ERROR_CODES = new Set<ErrorCode>([
  "invalidInput",
  "notFound",
  "healthBlocked",
  "unsafeGoal",
  "permissionDenied",
  "unsupported",
  "storage",
  "invalidBackup",
  "exportTooLarge",
  "newerSchema",
  "cancelled",
  "internal",
]);

export function toErrorCode(err: unknown): ErrorCode {
  if (typeof err === "string" && KNOWN_ERROR_CODES.has(err as ErrorCode)) {
    return err as ErrorCode;
  }
  if (err && typeof err === "object" && "code" in err) {
    const code = (err as { code?: unknown }).code;
    if (typeof code === "string" && KNOWN_ERROR_CODES.has(code as ErrorCode)) {
      return code as ErrorCode;
    }
  }
  return "internal";
}

/** Returns null for "cancelled" because closing a file dialog shows nothing. */
export function errorText(locale: Locale, code: ErrorCode): string | null {
  if (code === "cancelled") return null;
  return t(locale, `ui.error.${code}`);
}

export function formatNumber(locale: Locale, value: number): string {
  return new Intl.NumberFormat(locale).format(value);
}

/** Always 24-hour HH:MM (00:00..23:59, never 24:00). */
export function formatTime(locale: Locale, ms: number): string {
  return new Intl.DateTimeFormat(locale, {
    hour: "2-digit",
    minute: "2-digit",
    hourCycle: "h23",
  }).format(new Date(ms));
}

/**
 * Whether a time needs its weekday: "08:00" is read as the next 08:00, so a time 24 hours or more
 * ahead names its day. So does tomorrow on a day off.
 */
function needsDay(ms: number, now: Pick<Snapshot, "day" | "hold">): boolean {
  if (ms - Date.now() >= 86_400_000) return true;
  const noon = new Date(ms).setHours(12, 0, 0, 0);
  const days = Math.round((noon - dayToLocalNoon(now.day).getTime()) / 86_400_000);
  return days >= (now.hold === "dayOff" ? 1 : 2);
}

/** "08:00", or "Mon 08:00" when the day matters. */
export function formatWhen(
  locale: Locale,
  ms: number,
  now: Pick<Snapshot, "day" | "hold">,
): string {
  const time = formatTime(locale, ms);
  if (!needsDay(ms, now)) return time;
  const day = shortWeekday(locale, ms);
  return `${day.charAt(0).toLocaleUpperCase(locale)}${day.slice(1)} ${time}`;
}

function shortWeekday(locale: Locale, ms: number): string {
  // Portuguese ends it with a full stop.
  return new Intl.DateTimeFormat(locale, { weekday: "short" }).format(new Date(ms)).replace(/\.$/, "");
}

/** `key` with a time, or `key.day` when the day matters. */
export function tWhen(
  locale: Locale,
  key: string,
  ms: number,
  now: Pick<Snapshot, "day" | "hold">,
): string {
  return t(locale, needsDay(ms, now) ? `${key}.day` : key, {
    time: formatTime(locale, ms),
    day: new Intl.DateTimeFormat(locale, { weekday: "long" }).format(new Date(ms)),
    dayShort: shortWeekday(locale, ms),
  });
}

export function formatMinutes(minutes: number): string {
  const normalized = ((Math.round(minutes) % 1440) + 1440) % 1440;
  const h = Math.floor(normalized / 60);
  const m = normalized % 60;
  return `${String(h).padStart(2, "0")}:${String(m).padStart(2, "0")}`;
}

export function parseTimeInput(value: string): number | null {
  const match = /^(\d{2}):(\d{2})$/.exec(value.trim());
  if (!match) return null;
  const h = Number(match[1]);
  const m = Number(match[2]);
  if (h < 0 || h > 23 || m < 0 || m > 59) return null;
  return h * 60 + m;
}

/** What a person means by "7", "730", "7:30" or "07h30". `null` when it is not a time. */
export function readTyped(value: string): string | null {
  const match = /^(\d{1,2})(?:[:h.]?(\d{2}))?$/i.exec(value.trim());
  if (!match) return null;
  const time = `${match[1]!.padStart(2, "0")}:${match[2] ?? "00"}`;
  return parseTimeInput(time) === null ? null : time;
}

function dayToLocalNoon(day: Day): Date {
  const parts = day.split("-");
  const y = Number(parts[0] ?? 2026);
  const m = Number(parts[1] ?? 1);
  const d = Number(parts[2] ?? 1);
  return new Date(y, m - 1, d, 12, 0, 0, 0);
}

export function formatMonthTitle(
  locale: Locale,
  year: number,
  month1to12: number,
  referenceYear: number,
): string {
  const date = new Date(year, month1to12 - 1, 15, 12, 0, 0, 0);
  const monthName = new Intl.DateTimeFormat(locale, { month: "long" }).format(date);
  const capitalized = monthName.charAt(0).toLocaleUpperCase(locale) + monthName.slice(1);
  if (year === referenceYear) return capitalized;
  return `${capitalized} ${year}`;
}

export function formatWeekdayNarrow(locale: Locale, day: Day): string {
  const label = new Intl.DateTimeFormat(locale, { weekday: "narrow" }).format(dayToLocalNoon(day));
  return label.toLocaleUpperCase(locale);
}

export function formatWeekdayShortHeaders(locale: Locale): string[] {
  // Sunday 2026-12-27 through Saturday 2027-01-02 (week starts on Sunday like design).
  const headers: string[] = [];
  for (let i = 0; i < 7; i += 1) {
    const date = new Date(2026, 11, 27 + i, 12, 0, 0, 0);
    const label = new Intl.DateTimeFormat(locale, { weekday: "narrow" }).format(date);
    headers.push(label.toLocaleUpperCase(locale));
  }
  return headers;
}

export function formatEntryDayLabel(locale: Locale, entryDay: Day, todayDay: Day): string {
  if (entryDay === todayDay) return t(locale, "ui.history.today");
  return new Intl.DateTimeFormat(locale, { day: "numeric", month: "short" }).format(
    dayToLocalNoon(entryDay),
  );
}
