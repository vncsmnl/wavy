import { afterEach, describe, expect, it, vi } from "vitest";
import enUi from "../../locales/en/ui.json";
import ptBrUi from "../../locales/pt-BR/ui.json";
import type { ErrorCode } from "./contract";
import { errorText, formatMinutes, formatNumber, formatTime, formatWhen, plural, readTyped, tWhen } from "./i18n";

function extractParams(text: string): string[] {
  return [...text.matchAll(/\{(\w+)\}/g)].map((m) => m[1]!).sort();
}

describe("i18n", () => {
  afterEach(() => void vi.useRealTimers());

  it("keeps identical keys and {param} placeholders in en and pt-BR ui catalogues", () => {
    const enKeys = Object.keys(enUi).sort();
    const ptKeys = Object.keys(ptBrUi).sort();
    expect(ptKeys).toEqual(enKeys);

    for (const key of enKeys) {
      const enVal = (enUi as Record<string, string>)[key]!;
      const ptVal = (ptBrUi as Record<string, string>)[key]!;
      expect(ptVal.length, `empty pt-BR value for ${key}`).toBeGreaterThan(0);
      expect(enVal.length, `empty en value for ${key}`).toBeGreaterThan(0);
      expect(extractParams(ptVal), `param mismatch for ${key}`).toEqual(extractParams(enVal));
    }
  });

  it("handles pt-BR zero explicitly instead of Intl.PluralRules one", () => {
    expect(plural("pt-BR", "ui.history.days", 0)).toBe("0 dias");
    expect(plural("pt-BR", "ui.history.days", 1)).toBe("1 dia");
    expect(plural("pt-BR", "ui.history.days", 4)).toBe("4 dias");
    expect(plural("en", "ui.history.days", 0)).toBe("0 days");
    expect(plural("en", "ui.history.days", 1)).toBe("1 day");
    expect(plural("en", "ui.history.days", 4)).toBe("4 days");
  });

  it("maps every ErrorCode to neutral text and returns null for cancelled", () => {
    const codes: ErrorCode[] = [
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
    ];
    for (const code of codes) {
      if (code === "cancelled") {
        expect(errorText("en", code)).toBeNull();
        expect(errorText("pt-BR", code)).toBeNull();
      } else {
        expect(errorText("en", code)).toBeTruthy();
        expect(errorText("pt-BR", code)).toBeTruthy();
      }
    }
  });

  it("formats 24h midnight as 00:00 and localizes numbers", () => {
    const midnight = new Date(2026, 11, 30, 0, 5, 0, 0).getTime();
    expect(formatTime("en", midnight)).toBe("00:05");
    expect(formatTime("pt-BR", midnight)).toBe("00:05");
    expect(formatMinutes(0)).toBe("00:00");
    expect(formatMinutes(1439)).toBe("23:59");
    expect(formatNumber("pt-BR", 1000)).toBe("1.000");
    expect(formatNumber("en", 1000)).toBe("1,000");
  });

  it("reads a time the way people type it, always in 24 hours", () => {
    const typed: [string, string | null][] = [
      ["7", "07:00"], ["19", "19:00"], ["730", "07:30"], ["0730", "07:30"], ["7:30", "07:30"],
      ["19h30", "19:30"], ["19.30", "19:30"], ["23:59", "23:59"],
      ["24:00", null], ["12:60", null], ["7:3", null], ["7 PM", null], ["", null],
    ];
    for (const [value, time] of typed) expect(readTyped(value), value).toBe(time);
  });

  it("names the day of a time that is not today or tomorrow", () => {
    vi.useFakeTimers({ now: new Date(2027, 0, 3, 20, 0) });
    const monday = new Date(2027, 0, 4, 8, 0).getTime();
    const friday = { day: "2027-01-01", hold: null } as const;
    const sunday = { day: "2027-01-03", hold: null } as const;
    expect(formatWhen("en", monday, friday)).toBe("Mon 08:00");
    expect(formatWhen("pt-BR", monday, friday)).toBe("Seg 08:00");
    expect(formatWhen("en", monday, sunday)).toBe("08:00");
    // On a day off, tomorrow at 08:00 may be more than 24 hours away.
    expect(formatWhen("en", monday, { ...sunday, hold: "dayOff" })).toBe("Mon 08:00");
    expect(tWhen("en", "ui.widget.nextReminderAria", monday, sunday)).toBe("Next reminder at 08:00");
    expect(tWhen("en", "ui.widget.nextReminderAria", monday, friday)).toBe("Next reminder on Monday at 08:00");
    expect(tWhen("pt-BR", "ui.widget.pausedUntil", monday, friday)).toBe("Silêncio até seg, 08:00.");
  });

  it("names the day of a time 24 hours or more ahead, even when it is tomorrow", () => {
    // A silent Sunday at 01:00, paused until Monday.
    vi.useFakeTimers({ now: new Date(2027, 0, 3, 1, 0) });
    const monday = new Date(2027, 0, 4, 7, 0).getTime();
    const sunday = { day: "2027-01-03", hold: "paused" } as const;
    expect(tWhen("en", "ui.widget.pausedUntil", monday, sunday)).toBe("Quiet until Mon 07:00.");
    expect(tWhen("pt-BR", "ui.widget.pausedUntil", monday, sunday)).toBe("Silêncio até seg, 07:00.");
    vi.setSystemTime(new Date(2027, 0, 3, 7, 0));
    expect(formatWhen("en", monday, sunday)).toBe("Mon 07:00");
    vi.setSystemTime(new Date(2027, 0, 3, 7, 1));
    expect(formatWhen("en", monday, sunday)).toBe("07:00");
    expect(tWhen("pt-BR", "ui.widget.pausedUntil", monday, sunday)).toBe("Silêncio até as 07:00.");
  });
});
