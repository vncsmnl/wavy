import { preferences as defaultPreferences } from "../shared/fixtures";
import * as dom from "../shared/dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type {
  Commands,
  Evaluation,
  Events,
  FullSettings,
  History,
  Snapshot,
} from "../shared/contract";

const mockCall = vi.fn();
const mockOn = vi.fn();

vi.mock("../shared/api", () => ({
  call: (...args: unknown[]) => mockCall(...args),
  on: (...args: unknown[]) => mockOn(...args),
}));

import { SnapshotStore } from "../shared/store";
import { HistoryView } from "./history";
import { OnboardingView } from "./onboarding";
import { SettingsView } from "./settings";

type CommandName = keyof Commands;

function deferred<T>() {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

async function flush(): Promise<void> {
  for (let i = 0; i < 12; i += 1) {
    await Promise.resolve();
  }
}

async function clickAfterTyping(input: HTMLInputElement, button: HTMLButtonElement) {
  input.focus();
  input.value = "730";
  input.dispatchEvent(new Event("input"));
  button.dispatchEvent(new Event("pointerdown", { bubbles: true }));
  input.blur();
  await new Promise((resolve) => setTimeout(resolve));
  expect(button.isConnected).toBe(true);
  button.dispatchEvent(new Event("pointerup", { bubbles: true }));
  button.click();
  await new Promise((resolve) => setTimeout(resolve));
}

function makeSnapshot(overrides: Partial<Snapshot> = {}): Snapshot {
  return {
    day: "2026-12-30",
    pureMl: 1000,
    otherMl: 0,
    goalMl: 2000,
    mode: "active",
    hold: null,
    nextMs: new Date(2026, 11, 30, 18, 0, 0, 0).getTime(),
    paused: null,
    level: 3,
    ignored: 0,
    messageId: "widget.normal.1",
    openNoticeId: null,
    waterDueNow: false,
    nextBreak: null,
    openBreak: null,
    intervalMin: 120,
    quickMl: 250,
    snoozeMin: 10,
    breakSound: false,
    availableUpdate: null,
    onboarded: true,
    locale: "en",
    theme: "system",
    ...overrides,
  };
}

function makeSettings(overrides: Partial<FullSettings> = {}): FullSettings {
  return {
    profile: {
      age: 30,
      sex: "m",
      weightG: null,
      heightMm: null,
      activity: "moderate",
      heat: "moderate",
      screening: "no",
      professionalMl: null,
    },
    preferences: {
      ...defaultPreferences,
      wakeMin: 7 * 60,
      sleepMin: 23 * 60,
      quickMl: 250,
      snoozeMin: 10,
      initialLevel: 3,
      sound: true,
      language: "en",
      theme: "system",
    },
    goal: {
      id: "g-1",
      effectiveDay: "2026-12-01",
      method: "efsa2010-v1",
      pureMl: 2000,
      totalMl: 2500,
      foodMl: 500,
      drinksMl: 0,
      createdMs: new Date(2026, 11, 1, 8, 0, 0, 0).getTime(),
    },
    evaluation: {
      status: "partial",
      reason: "ready",
      totalMl: 2500,
      foodMl: 500,
      drinksMl: 0,
      pureMl: 2000,
      intervalMin: 120,
    },
    autostart: true,
    notifications: "granted",
    tray: true,
    version: "0.1.0",
    ...overrides,
  };
}

function makeHistory(from: string, to: string, overrides: Partial<History> = {}): History {
  const days: History["days"] = [];
  const [fy, fm, fd] = from.split("-").map(Number);
  const [ty, tm, td] = to.split("-").map(Number);
  const cur = new Date(fy!, fm! - 1, fd!, 12, 0, 0, 0);
  const end = new Date(ty!, tm! - 1, td!, 12, 0, 0, 0);
  while (cur <= end) {
    const day = `${cur.getFullYear()}-${String(cur.getMonth() + 1).padStart(2, "0")}-${String(cur.getDate()).padStart(2, "0")}`;
    days.push({ day, pureMl: 1000, otherMl: 0, goalMl: 2000, met: false });
    cur.setDate(cur.getDate() + 1);
  }
  return { days, entries: [], notices: [], streak: 0, averageMl: 1000, ...overrides };
}

function makeStore(initial: Snapshot) {
  let listener: ((snap: Snapshot) => void) | null = null;
  const store = new SnapshotStore({
    getSnapshot: async () => initial,
    subscribe: async (h) => {
      listener = h;
      return () => {};
    },
  });
  return {
    store,
    push: (snap: Snapshot) => listener?.(snap),
  };
}

beforeEach(() => {
  vi.resetModules();
  mockCall.mockReset();
  mockOn.mockReset();
  mockOn.mockImplementation(async () => () => {});
  document.body.innerHTML = `<div id="app"></div><div id="live"></div>`;
  window.history.replaceState(null, "", "/panel.html#settings");
});

describe("Adding an entry in History", () => {
  afterEach(() => vi.restoreAllMocks());

  const key = (name: string) => document.querySelector<HTMLButtonElement>(`[data-focus-key="${name}"]`)!;
  const button = (text: string) => [...document.querySelectorAll("button")].find((b) => b.textContent === text)!;
  const time = () => document.querySelector<HTMLInputElement>("#edit-entry-time")!;
  const adds = () => mockCall.mock.calls.filter(([name]) => name === "add_entry");

  async function open(now = new Date(2026, 11, 30, 16, 25)) {
    const clock = vi.spyOn(Date, "now").mockReturnValue(now.getTime());
    const snap = makeSnapshot({ day: dom.localDayOf(now.getTime()), quickMl: 350 });
    const { store, push } = makeStore(snap);
    const entries: History["entries"] = [];
    mockCall.mockImplementation(async (name: CommandName, args) => {
      if (name === "get_history") {
        const result = makeHistory(args.from, args.to, { entries: [...entries] });
        for (const day of result.days) {
          day.pureMl = entries.filter((e) => e.day === day.day && e.kind === "water")
            .reduce((sum, e) => sum + e.ml, 0);
        }
        return result;
      }
      if (name === "add_entry") {
        entries.push({ ...args.entry, day: dom.localDayOf(args.entry.occurredMs), zone: "UTC" });
        return snap;
      }
      return null;
    });
    await store.start();
    const view = new HistoryView(document.getElementById("app")!, store);
    store.subscribe(() => view.onSnapshot());
    await view.mount();
    return { clock, push, snap, entries };
  }

  it.each(["week", "cal"])("adds one glass to an empty %s day and refreshes totals", async (range) => {
    await open();
    if (range === "cal") button("Month").click();
    const day = `${range}-2026-12-29`;
    key(day).click();
    button("Add entry").click();
    expect(time().value).toBe("12:00");
    expect(key("edit-time-toggle").textContent).toContain("Dec 29, 2026");
    expect(document.querySelector<HTMLInputElement>("#edit-entry-ml")!.value).toBe("350");
    expect(document.querySelector(".btn--danger-soft")).toBeNull();
    button("Cancel").click();
    expect(key(day).classList.contains("is-selected")).toBe(true);
    button("Add entry").click();
    const save = button("Save");
    save.click();
    save.click();
    await flush();
    expect(adds()).toHaveLength(1);
    expect(adds()[0]![1].entry).toMatchObject({
      kind: "water", ml: 350, label: null, occurredMs: new Date(2026, 11, 29, 12).getTime(),
    });
    expect(key(day).classList.contains("is-selected")).toBe(true);
    expect(key(day).getAttribute("aria-label")).toContain("350");
    expect(document.querySelector(".entry-row")?.textContent).toContain("350");
  });

  it("logs now when the time of today is left alone", async () => {
    const now = new Date("2026-11-01T01:30:45-05:00");
    await open(now);
    button("Add entry").click();
    expect(time().value).toBe(dom.extractLocalTimeInput(now.getTime()));
    key("history-entry-kind-other").click();
    button("Save").click();
    await flush();
    expect(adds()[0]![1].entry).toMatchObject({ kind: "other", label: null, occurredMs: null });
  });

  it("keeps the date across midnight and saves a named drink at 00:00", async () => {
    const { clock, push, snap } = await open(new Date(2026, 11, 31, 23, 59));
    button("Add entry").click();
    expect(time().value).toBe("23:59");
    clock.mockReturnValue(new Date(2027, 0, 1, 0, 1).getTime());
    push({ ...snap, day: "2027-01-01" });
    key("history-entry-kind-other").click();
    const label = document.querySelector<HTMLInputElement>("#edit-entry-label")!;
    label.value = " Tea ";
    label.dispatchEvent(new Event("input"));
    time().value = "00:00";
    button("Save").click();
    await flush();
    expect(adds()[0]![1].entry).toMatchObject({
      kind: "other", label: "Tea", occurredMs: new Date(2026, 11, 31).getTime(),
    });
    expect(key("week-2026-12-31").classList.contains("is-selected")).toBe(true);
  });

  it("rejects future times and hides Add on future and expired dates", async () => {
    await open();
    button("Add entry").click();
    time().value = "16:26";
    button("Save").click();
    expect(document.querySelector('[role="alert"]')?.textContent).toContain("Check the entered values");
    expect(adds()).toHaveLength(0);
    button("Cancel").click();
    button("Month").click();
    key("cal-2026-12-31").click();
    expect(key("history-add")).toBeNull();
    for (let i = 0; i < 12; i++) key("month-prev").click();
    await flush();
    key("cal-2025-12-01").click();
    expect(key("history-add")).toBeNull();
    key("cal-2025-12-29").click();
    button("Add entry").click();
    button("Save").click();
    expect(adds()).toHaveLength(0);
    expect(document.querySelector('[role="alert"]')).not.toBeNull();
  });

  it("rejects a skipped daylight saving time instead of saving the next hour", async () => {
    await open(new Date(2026, 2, 9, 10));
    key("week-2026-03-08").click();
    button("Add entry").click();
    time().value = "02:30";
    // Model the spring clock change even when the test machine has no daylight saving.
    if (new Date(2026, 2, 8, 2, 30).getHours() === 2) {
      vi.spyOn(dom, "combineDayAndTime").mockReturnValueOnce(new Date(2026, 2, 8, 3, 30).getTime());
    }
    button("Save").click();
    expect(adds()).toHaveLength(0);
    expect(document.querySelector('[role="alert"]')?.textContent).toContain("Check the entered values");
  });

  it.each([
    [5 * 60_000, true],
    [5 * 60_000 + 1, false],
    [4 * 3_600_000, false],
  ])("logs an untouched time as now only while it is fresh (%i ms)", async (age, isNow) => {
    const opened = new Date(2026, 11, 30, 10, 0, 20).getTime();
    const { clock } = await open(new Date(opened));
    button("Add entry").click();
    clock.mockReturnValue(opened + age);
    button("Save").click();
    await flush();
    expect(adds()[0]![1].entry.occurredMs).toBe(isNow ? null : opened);
  });

  it.each(["add", "edit"])("shows a drink logged elsewhere after cancelling %s", async (form) => {
    const { entries, push, snap } = await open();
    const glass = (id: string, ml: number) => ({
      id, day: "2026-12-30", occurredMs: Date.now(), zone: "UTC", kind: "water" as const, ml, label: null,
    });
    entries.push(glass("old", 200));
    push({ ...snap });
    await flush();
    if (form === "add") button("Add entry").click();
    else key("entry-old").click();
    entries.push(glass("tray", 330));
    push({ ...snap });
    await flush();
    button("Cancel").click();
    expect(key("entry-old")).not.toBeNull();
    const heading = () => document.querySelector("h1");
    expect(document.activeElement).toBe(heading());
    await flush();
    expect(key("entry-tray")).not.toBeNull();
    expect(document.activeElement).toBe(heading());
  });

  it("does not redraw a form opened while Cancel reloads", async () => {
    await open();
    button("Add entry").click();
    button("Cancel").click();
    button("Add entry").click();
    const form = document.querySelector("main");
    await flush();
    expect(document.querySelector("main")).toBe(form);
  });
});

describe("Import preview lifetime", () => {
  it.each(["cancel", "back", "dispose", "late back", "late dispose", "retry"])(
    "handles %s",
    async (action) => {
      const result = deferred<{ token: string; schemaVersion: number; entries: number }>();
      mockCall.mockImplementation(async (name: CommandName) => {
        if (name === "get_settings") return makeSettings();
        if (name === "preview_import") return result.promise;
        if (name === "apply_import") throw "storage";
        return null;
      });
      const app = document.getElementById("app")!;
      const { store } = makeStore(makeSnapshot());
      await store.start();
      const view = new SettingsView(app, store);
      await view.mount();
      const click = (text: string) =>
        [...app.querySelectorAll("button")].find((b) => b.textContent?.includes(text))!.click();
      click("Your data");
      click("Restore from JSON");
      const preview = { token: "test", schemaVersion: 3, entries: 2 };
      if (!action.startsWith("late")) {
        result.resolve(preview);
        await flush();
      }
      if (action === "retry") {
        click("Replace data");
        await flush();
        click("Replace data");
        await flush();
        expect(mockCall.mock.calls.filter(([name]) => name === "apply_import")).toHaveLength(2);
        expect(mockCall).not.toHaveBeenCalledWith("discard_import", { token: "test" });
        return;
      }
      if (action === "cancel") click("Cancel");
      else if (action.endsWith("back")) app.querySelector<HTMLButtonElement>(".back-btn")!.click();
      else view.dispose();
      result.resolve(preview);
      await flush();
      expect(mockCall).toHaveBeenCalledWith("discard_import", { token: "test" });
      expect(mockCall.mock.calls.filter(([name]) => name === "discard_import")).toHaveLength(1);
    },
  );
});

describe("Audit regressions — panel (Findings 1-7, 9)", () => {
  it("Finding 1: keeps an off goal off on a weight-only edit", async () => {
    const offSettings = makeSettings({ goal: null });
    mockCall.mockImplementation(async (name: CommandName) => {
      if (name === "get_settings") return offSettings;
      if (name === "save_profile") return makeSnapshot({ goalMl: null, mode: "noGoal" });
      return null;
    });

    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot({ goalMl: null, mode: "noGoal" }));
    await store.start();
    const view = new SettingsView(app, store);
    await view.mount();

    const goalRow = [...app.querySelectorAll("button.row--button")].find((b) =>
      b.textContent?.includes("Goal and profile"),
    ) as HTMLButtonElement;
    goalRow.click();

    const manualTab = [...app.querySelectorAll('[role="radio"]')].find((b) =>
      b.textContent?.includes("Chosen by me"),
    ) as HTMLButtonElement;
    expect(manualTab.getAttribute("aria-checked")).toBe("true");
    const manualInput = app.querySelector("#set-manual-ml") as HTMLInputElement;
    expect(manualInput.value).toBe("");

    const bodyRow = [...app.querySelectorAll("button.row--button")].find((b) =>
      b.textContent?.includes("Weight and height"),
    ) as HTMLButtonElement;
    bodyRow.click();

    const weightInput = app.querySelector("#set-weight") as HTMLInputElement;
    weightInput.value = "75";
    weightInput.dispatchEvent(new Event("change"));

    const saveBtn = [...app.querySelectorAll("button")].find(
      (b) => b.textContent === "Save",
    ) as HTMLButtonElement;
    saveBtn.click();
    await flush();

    const callArgs = mockCall.mock.calls.find((c) => c[0] === "save_profile")?.[1];
    expect(callArgs.goal).toEqual({ method: "off" });
    expect(callArgs.profile.weightG).toBe(75000);
  });

  it("Finding 2: clears stale estimate immediately and ignores out-of-order evaluations", async () => {
    const ev1 = deferred<Evaluation>();
    const ev2 = deferred<Evaluation>();
    let evalCount = 0;

    mockCall.mockImplementation(async (name: CommandName) => {
      if (name === "get_settings") return makeSettings();
      if (name === "evaluate_profile") {
        evalCount += 1;
        return evalCount === 1 ? ev1.promise : ev2.promise;
      }
      return makeSnapshot();
    });

    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot());
    await store.start();
    const view = new SettingsView(app, store);
    await view.mount();

    const goalRow = [...app.querySelectorAll("button.row--button")].find((b) =>
      b.textContent?.includes("Goal and profile"),
    ) as HTMLButtonElement;
    goalRow.click();

    // First change: moderate drinks change (slow ev1).
    const sexSelect = app.querySelector("#set-sex") as HTMLSelectElement;
    sexSelect.value = "f";
    sexSelect.dispatchEvent(new Event("change"));

    // Immediately change heat to hot (ev2).
    const heatSelect = app.querySelector("#set-heat") as HTMLSelectElement;
    heatSelect.value = "hot";
    heatSelect.dispatchEvent(new Event("change"));

    expect(app.querySelector(".goal-display__num")?.textContent).toBe("—");
    const savePending = [...app.querySelectorAll("button")].find(
      (b) => b.textContent === "Save",
    ) as HTMLButtonElement;
    expect(savePending.disabled).toBe(true);

    ev2.resolve({
      status: "insufficient",
      reason: "outsideReference",
      totalMl: null,
      foodMl: null,
      drinksMl: null,
      pureMl: null,
      intervalMin: null,
    });
    await flush();

    // Stale ev1 arrives afterwards with 2,000 ml.
    ev1.resolve({
      status: "partial",
      reason: "ready",
      totalMl: 2500,
      foodMl: 500,
      drinksMl: 0,
      pureMl: 2000,
      intervalMin: 120,
    });
    await flush();

    expect(app.querySelector(".goal-display__num")?.textContent).toBe("—");
    const saveAfter = [...app.querySelectorAll("button")].find(
      (b) => b.textContent === "Save",
    ) as HTMLButtonElement;
    expect(saveAfter.disabled).toBe(true);
  });

  it.each([null, 0])("shows History tabs for an empty week with average %s only after tracking", async (averageMl) => {
    mockCall.mockImplementation(async (name: CommandName, args: { from: string; to: string }) =>
      name === "get_history" ? makeHistory(args.from, args.to, { averageMl }) : null);
    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot());
    await store.start();
    await new HistoryView(app, store).mount();
    expect(!!app.querySelector(".empty-state")).toBe(averageMl === null);
    expect(!!app.querySelector('[role="tablist"]')).toBe(averageMl !== null);
    if (averageMl === null) {
      [...app.querySelectorAll("button")].find((b) => b.textContent === "Choose a day")!.click();
      expect(document.activeElement).toBe(app.querySelector('[aria-selected="true"]'));
      expect(app.querySelector('[data-focus-key="week-2026-12-29"]')).not.toBeNull();
    }
  });

  it.each([true, false])("keeps Sound and hours together when Sound is pending: %s", async (pending) => {
    const settings = makeSettings();
    const gate = deferred<void>();
    mockCall.mockImplementation(async (name: CommandName, args: FullSettings) => {
      if (name === "get_settings") return structuredClone(settings);
      if (name === "save_preferences") {
        if (pending) await gate.promise;
        settings.preferences = args.preferences;
        return makeSnapshot();
      }
      return null;
    });
    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot());
    await store.start();
    await new SettingsView(app, store).mount();
    app.querySelector<HTMLButtonElement>('[data-focus-key="set-wake-toggle"]')!.click();
    await clickAfterTyping(app.querySelector("#set-wake")!, app.querySelector('[role="switch"][aria-label="Sound"]')!);
    gate.resolve();
    await flush();
    await flush();
    expect(settings.preferences).toMatchObject({ wakeMin: 450, sound: false });
  });

  it.each(["set", "onb"])("restores refused hours and shows errors in %s", async (prefix) => {
    mockCall.mockImplementation(async (name: CommandName, args: FullSettings) => {
      if (name === "get_settings") return makeSettings();
      if (name === "save_preferences") {
        throw { code: args.preferences.wakeMin === 1200 ? "unsafeGoal" : "invalidInput" };
      }
      return null;
    });
    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot());
    await store.start();
    if (prefix === "set") await new SettingsView(app, store).mount();
    else {
      await new OnboardingView(app, store).mount();
      [...app.querySelectorAll("button")].find((b) => b.textContent?.trim() === "None of these")!.click();
    }
    app.querySelector<HTMLButtonElement>(`[data-focus-key="${prefix}-wake-toggle"]`)!.click();
    for (const time of ["23:00", "22:00", "20:00"]) {
      const wake = () => app.querySelector<HTMLInputElement>(`#${prefix}-wake`)!;
      wake().value = time;
      wake().dispatchEvent(new Event("change"));
      await flush();
      expect(wake().value).toBe("07:00");
      expect(app.querySelector('[role="alert"]')?.textContent).toContain(
        time === "20:00" ? "above the limit" : "Check the entered values",
      );
    }
  });

  it.each(["pointer", "programmatic"])("preserves exact volume-only timestamps and saves travel time by %s click", async (click) => {
    const exactMs = new Date(2026, 11, 30, 14, 22, 43, 789).getTime();
    const travelMs = new Date(2026, 11, 30, 1, 10, 0, 0).getTime();
    const entry1 = {
      id: "e-1",
      kind: "water" as const,
      label: null,
      ml: 250,
      occurredMs: exactMs,
      zone: "America/Sao_Paulo",
      day: "2026-12-30",
    };
    const entry2 = {
      id: "e-2",
      kind: "water" as const,
      label: null,
      ml: 200,
      occurredMs: travelMs,
      zone: "Pacific/Honolulu",
      day: "2026-12-29",
    };

    mockCall.mockImplementation(async (name: CommandName, args?: { from: string; to: string }) => {
      if (name === "get_history" && args) {
        return makeHistory(args.from, args.to, { entries: [entry1, entry2] });
      }
      if (name === "edit_entry") return makeSnapshot();
      return null;
    });

    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot({ day: "2026-12-30" }));
    await store.start();
    const view = new HistoryView(app, store);
    await view.mount();

    // Volume-only edit on entry1 preserves exact milliseconds.
    const rows1 = [...app.querySelectorAll("button.entry-row")] as HTMLButtonElement[];
    rows1[0]!.click();
    const mlInput = app.querySelector("#edit-entry-ml") as HTMLInputElement;
    mlInput.value = "300";
    mlInput.dispatchEvent(new Event("input"));
    const saveBtn = [...app.querySelectorAll("button")].find(
      (b) => b.textContent === "Save",
    ) as HTMLButtonElement;
    saveBtn.click();
    await flush();

    const editCall1 = mockCall.mock.calls.find((c) => c[0] === "edit_entry")?.[1];
    expect(editCall1.edit.occurredMs).toBe(exactMs);
    expect(editCall1.edit.ml).toBe(300);

    // Time edit on entry2 (day differs from local day due to travel) uses local day and displays zone.
    mockCall.mockClear();
    (app.querySelector('[data-focus-key="week-2026-12-29"]') as HTMLButtonElement).click();
    const rows2 = [...app.querySelectorAll("button.entry-row")] as HTMLButtonElement[];
    rows2[0]!.click();
    const timeRow = [...app.querySelectorAll("button.row--button")].find((b) =>
      b.textContent?.includes("Time"),
    ) as HTMLButtonElement;
    timeRow.click();

    const timeInput = app.querySelector("#edit-entry-time") as HTMLInputElement;
    const expectedZone = Intl.DateTimeFormat().resolvedOptions().timeZone;
    expect(app.textContent).toContain(expectedZone);

    const saveBtn2 = [...app.querySelectorAll("button")].find(
      (b) => b.textContent === "Save",
    ) as HTMLButtonElement;
    if (click === "pointer") await clickAfterTyping(timeInput, saveBtn2);
    else {
      timeInput.focus();
      timeInput.value = "730";
      timeInput.dispatchEvent(new Event("input"));
      saveBtn2.click();
    }
    await flush();

    const editCall2 = mockCall.mock.calls.find((c) => c[0] === "edit_entry")?.[1];
    expect(editCall2.edit.occurredMs).toBe(new Date(2026, 11, 30, 7, 30, 0, 0).getTime());
  });

  it("Finding 4: renders null screening as Not answered instead of Not sure", async () => {
    const legacySettings = makeSettings({
      profile: {
        age: 30,
        sex: "m",
        weightG: null,
        heightMm: null,
        activity: "moderate",
        heat: "moderate",
        screening: null,
        professionalMl: null,
      },
      goal: {
        id: "g-manual",
        effectiveDay: "2026-12-01",
        method: "manual",
        pureMl: 1800,
        totalMl: null,
        foodMl: null,
        drinksMl: null,
        createdMs: Date.now(),
      },
      evaluation: {
        status: "insufficient",
        reason: "notAsked",
        totalMl: null,
        foodMl: null,
        drinksMl: null,
        pureMl: null,
        intervalMin: null,
      },
    });

    mockCall.mockImplementation(async (name: CommandName) => {
      if (name === "get_settings") return legacySettings;
      if (name === "evaluate_profile") return legacySettings.evaluation;
      if (name === "save_profile") return makeSnapshot({ goalMl: 1800, mode: "active" });
      return null;
    });

    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot({ goalMl: 1800, mode: "active" }));
    await store.start();
    const view = new SettingsView(app, store);
    await view.mount();

    const goalRow = [...app.querySelectorAll("button.row--button")].find((b) =>
      b.textContent?.includes("Goal and profile"),
    ) as HTMLButtonElement;
    goalRow.click();

    const healthSelect = app.querySelector("#set-health") as HTMLSelectElement;
    expect(healthSelect.selectedOptions[0]?.textContent).toBe("Not answered");
    expect(healthSelect.value).toBe("");

    // Saving unchanged preserves screening: null and manual goal 1800.
    const save1 = [...app.querySelectorAll("button")].find(
      (b) => b.textContent === "Save",
    ) as HTMLButtonElement;
    save1.click();
    await flush();
    const firstCall = mockCall.mock.calls.find((c) => c[0] === "save_profile")?.[1];
    expect(firstCall.profile.screening).toBeNull();
    expect(firstCall.goal).toEqual({ method: "manual", pureMl: 1800 });

    // Selecting "unsure" explicitly sends screening: "unsure" and goal: off.
    mockCall.mockClear();
    const goalRow2 = [...app.querySelectorAll("button.row--button")].find((b) =>
      b.textContent?.includes("Goal and profile"),
    ) as HTMLButtonElement;
    goalRow2.click();
    const healthSelect2 = app.querySelector("#set-health") as HTMLSelectElement;
    healthSelect2.value = "unsure";
    healthSelect2.dispatchEvent(new Event("change"));
    await flush();
    const save2 = [...app.querySelectorAll("button")].find(
      (b) => b.textContent === "Save",
    ) as HTMLButtonElement;
    save2.click();
    await flush();
    const secondCall = mockCall.mock.calls.find((c) => c[0] === "save_profile")?.[1];
    expect(secondCall.profile.screening).toBe("unsure");
    expect(secondCall.goal).toEqual({ method: "off" });
  });

  it("Finding 5: ignores stale History month and week responses", async () => {
    const novDeferred = deferred<History>();
    const decDeferred = deferred<History>();
    const slowWeek = deferred<History>();
    const fastWeek = deferred<History>();
    let monthPrevCount = 0;
    let weekReqCount = 0;

    mockCall.mockImplementation(async (name: CommandName, args?: { from: string; to: string }) => {
      const dummyEntry = {
        id: "e-w",
        kind: "water" as const,
        label: null,
        ml: 500,
        occurredMs: new Date(2026, 11, 30, 10, 0, 0, 0).getTime(),
        zone: "America/Sao_Paulo",
        day: "2026-12-30",
      };
      if (name === "get_history" && args) {
        if (args.from === "2026-11-01") {
          monthPrevCount += 1;
          return novDeferred.promise;
        }
        if (args.from === "2026-12-01") {
          return monthPrevCount > 0 ? decDeferred.promise : makeHistory(args.from, args.to, { entries: [dummyEntry] });
        }
        if (args.from === "2026-12-24") {
          weekReqCount += 1;
          if (weekReqCount === 1) return makeHistory(args.from, args.to, { averageMl: 1000, entries: [dummyEntry] });
          if (weekReqCount === 2) return slowWeek.promise;
          return fastWeek.promise;
        }
        return makeHistory(args.from, args.to, { entries: [dummyEntry] });
      }
      return null;
    });

    const app = document.getElementById("app")!;
    const { store, push } = makeStore(makeSnapshot({ day: "2026-12-30" }));
    await store.start();
    const view = new HistoryView(app, store);
    await view.mount();

    // Two overlapping week refreshes via snapshot updates.
    push(makeSnapshot({ day: "2026-12-30", pureMl: 1200 }));
    view.onSnapshot();
    push(makeSnapshot({ day: "2026-12-30", pureMl: 1500 }));
    view.onSnapshot();

    const dummyEntry = {
      id: "e-w",
      kind: "water" as const,
      label: null,
      ml: 500,
      occurredMs: new Date(2026, 11, 30, 10, 0, 0, 0).getTime(),
      zone: "America/Sao_Paulo",
      day: "2026-12-30",
    };
    fastWeek.resolve(makeHistory("2026-12-24", "2026-12-30", { averageMl: 1750, entries: [dummyEntry] }));
    await flush();
    slowWeek.resolve(makeHistory("2026-12-24", "2026-12-30", { averageMl: 999, entries: [dummyEntry] }));
    await flush();
    expect(app.querySelector(".stat__num")?.textContent).toBe("1,750 ml");

    // Switch to Month tab, go Prev (Nov, slow), then Next (Dec, fast with day 15 met).
    const monthTab = [...app.querySelectorAll('[role="tab"]')].find(
      (b) => b.textContent === "Month",
    ) as HTMLButtonElement;
    monthTab.click();
    (app.querySelector('button[aria-label="Previous month"]') as HTMLButtonElement).click();
    (app.querySelector('button[aria-label="Next month"]') as HTMLButtonElement).click();

    const decHistory = makeHistory("2026-12-01", "2026-12-31");
    decHistory.days.find((d) => d.day === "2026-12-15")!.met = true;
    decDeferred.resolve(decHistory);
    await flush();

    const novHistory = makeHistory("2026-11-01", "2026-11-30");
    novHistory.days.find((d) => d.day === "2026-11-15")!.met = false;
    novDeferred.resolve(novHistory);
    await flush();

    const day15 = [...app.querySelectorAll("button.cal-day")].find((b) => b.textContent === "15");
    expect(day15?.classList.contains("is-met")).toBe(true);
  });

  it("Finding 6: advances default History selection across midnight while keeping explicit selection", async () => {
    const sampleEntry = {
      id: "e-m",
      kind: "water" as const,
      label: null,
      ml: 500,
      occurredMs: new Date(2026, 11, 31, 10, 0, 0, 0).getTime(),
      zone: "America/Sao_Paulo",
      day: "2026-12-31",
    };
    mockCall.mockImplementation(async (name: CommandName, args?: { from: string; to: string }) => {
      if (name === "get_history" && args) return makeHistory(args.from, args.to, { entries: [sampleEntry] });
      return null;
    });

    const app = document.getElementById("app")!;
    const { store, push } = makeStore(makeSnapshot({ day: "2026-12-31" }));
    await store.start();
    const view = new HistoryView(app, store);
    await view.mount();

    // Midnight rollover while following today.
    push(makeSnapshot({ day: "2027-01-01" }));
    view.onSnapshot();
    await flush();

    const todayBar = [...app.querySelectorAll("button.week-day")].find((b) =>
      b.textContent?.includes("Today"),
    );
    expect(todayBar?.classList.contains("is-selected")).toBe(true);

    const monthTab = [...app.querySelectorAll('[role="tab"]')].find(
      (b) => b.textContent === "Month",
    ) as HTMLButtonElement;
    monthTab.click();
    expect(app.querySelector(".month-title")?.textContent).toBe("January");

    // Explicit older day + older month must survive the next rollover.
    (app.querySelector('button[aria-label="Previous month"]') as HTMLButtonElement).click();
    await flush();
    const day29 = [...app.querySelectorAll("button.cal-day")].find(
      (b) => b.textContent === "29",
    ) as HTMLButtonElement;
    day29.click();

    push(makeSnapshot({ day: "2027-01-02" }));
    view.onSnapshot();
    await flush();
    expect(app.querySelector(".month-title")?.textContent).toBe("December 2026");
    const day29After = [...app.querySelectorAll("button.cal-day")].find(
      (b) => b.textContent === "29",
    );
    expect(day29After?.classList.contains("is-selected")).toBe(true);
  });

  it("Finding 7: keeps focus on the health screening checkbox when toggled", async () => {
    mockCall.mockImplementation(async (name: CommandName) => {
      if (name === "get_settings") {
        return makeSettings({
          profile: {
            age: null,
            sex: null,
            weightG: null,
            heightMm: null,
            activity: "moderate",
            heat: "unknown",
            screening: null,
            professionalMl: null,
          },
          goal: null,
        });
      }
      return null;
    });

    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot({ goalMl: null, mode: "noGoal", onboarded: false }));
    await store.start();
    const view = new OnboardingView(app, store);
    await view.mount();

    const checkbox = app.querySelector("#health-check-1") as HTMLInputElement;
    checkbox.focus();
    checkbox.checked = true;
    checkbox.dispatchEvent(new Event("change"));

    expect(document.activeElement).toBe(checkbox);
    expect(app.textContent).toContain("Continue without estimate");
  });

  it("Finding 9: detaches old panel root so a late History mount cannot repaint Settings", async () => {
    const slowHistory = deferred<History>();
    let panelHandler: ((panel: Events["wavy://panel"]) => void) | null = null;

    mockOn.mockImplementation(async (event: keyof Events, handler: (p: unknown) => void) => {
      if (event === "wavy://panel") panelHandler = handler as (p: Events["wavy://panel"]) => void;
      return () => {};
    });
    mockCall.mockImplementation(async (name: CommandName) => {
      if (name === "get_snapshot") return makeSnapshot();
      if (name === "get_history") return slowHistory.promise;
      if (name === "get_settings") return makeSettings();
      return null;
    });

    window.history.replaceState(null, "", "/panel.html#history");
    await import("./main");
    await flush();

    // Switch to Settings before slow History mount resolves.
    panelHandler!("settings");
    await flush();
    expect(document.getElementById("app")?.querySelector("h1")?.textContent).toBe("Settings");

    slowHistory.resolve(makeHistory("2026-12-24", "2026-12-30"));
    await flush();

    expect(document.getElementById("app")?.querySelector("h1")?.textContent).toBe("Settings");
    expect(document.getElementById("app")?.querySelector(".week-chart")).toBeNull();
  });
});

describe("Audit 2 regressions (Findings 1-3, 5)", () => {
  it("Finding 1: disposed onboarding ignores late save_profile and late request_notifications without closing Settings", async () => {
    // Part A: passive save resolves after switching to Settings.
    const slowPassiveSave = deferred<Snapshot>();
    let panelHandler: ((panel: Events["wavy://panel"]) => void) | null = null;
    mockOn.mockImplementation(async (event: keyof Events, handler: (p: unknown) => void) => {
      if (event === "wavy://panel") panelHandler = handler as (p: Events["wavy://panel"]) => void;
      return () => {};
    });
    mockCall.mockImplementation(async (name: CommandName) => {
      if (name === "get_snapshot") return makeSnapshot({ onboarded: false, mode: "noGoal", goalMl: null });
      if (name === "get_settings") return makeSettings({ goal: null });
      if (name === "save_profile") return slowPassiveSave.promise;
      if (name === "request_notifications") return "granted";
      if (name === "close_window") return null;
      return null;
    });

    window.history.replaceState(null, "", "/panel.html#onboarding");
    await import("./main");
    await flush();

    const app = document.getElementById("app")!;
    [...app.querySelectorAll("button")].find((b) => b.textContent?.trim() === "Not sure")!.click();
    [...app.querySelectorAll("button")].find((b) => b.textContent?.trim() === "Continue")!.click();
    await flush();
    [...app.querySelectorAll("button")].find((b) => b.textContent?.trim() === "Get started")!.click();
    await flush();
    expect(mockCall.mock.calls.filter((c) => c[0] === "save_profile")).toHaveLength(1);
    panelHandler!("settings");
    await flush();
    expect(app.querySelector("h1")?.textContent).toBe("Settings");

    slowPassiveSave.resolve(makeSnapshot({ onboarded: true, mode: "passive", goalMl: null }));
    await flush();
    expect(mockCall.mock.calls.filter((c) => c[0] === "request_notifications")).toHaveLength(0);
    expect(mockCall.mock.calls.filter((c) => c[0] === "close_window")).toHaveLength(0);
    expect(app.querySelector("h1")?.textContent).toBe("Settings");

    // Part B: active request_notifications resolves after switching to Settings.
    vi.resetModules();
    mockCall.mockReset();
    mockOn.mockReset();
    document.body.innerHTML = `<div id="app"></div><div id="live"></div>`;
    const slowNotif = deferred<"granted">();
    mockOn.mockImplementation(async (event: keyof Events, handler: (p: unknown) => void) => {
      if (event === "wavy://panel") panelHandler = handler as (p: Events["wavy://panel"]) => void;
      return () => {};
    });
    mockCall.mockImplementation(async (name: CommandName) => {
      if (name === "get_snapshot") return makeSnapshot({ onboarded: false });
      if (name === "get_settings") return makeSettings();
      if (name === "evaluate_profile") {
        return {
          status: "partial",
          reason: "ready",
          totalMl: 2500,
          foodMl: 500,
          drinksMl: 0,
          pureMl: 2000,
          intervalMin: 120,
        };
      }
      if (name === "save_profile") return makeSnapshot({ onboarded: true, mode: "active", goalMl: 2000 });
      if (name === "request_notifications") return slowNotif.promise;
      if (name === "close_window") return null;
      return null;
    });

    window.history.replaceState(null, "", "/panel.html#onboarding");
    await import("./main");
    await flush();

    const app2 = document.getElementById("app")!;
    [...app2.querySelectorAll("button")].find((b) => b.textContent?.trim() === "None of these")!.click();
    (app2.querySelector('[data-focus-key="onb-continue"]') as HTMLButtonElement).click();
    await flush();
    [...app2.querySelectorAll("button")].find((b) => b.textContent?.trim() === "Use 2,000 ml")!.click();
    await flush();
    panelHandler!("settings");
    await flush();
    expect(app2.querySelector("h1")?.textContent).toBe("Settings");

    slowNotif.resolve("granted");
    await flush();
    expect(mockCall.mock.calls.filter((c) => c[0] === "close_window")).toHaveLength(0);
    expect(app2.querySelector("h1")?.textContent).toBe("Settings");
  });

  it("Finding 2: fault updates only the status banner without rebuilding forms or losing uncommitted drafts", async () => {
    const slowEval = deferred<Evaluation>();
    mockCall.mockImplementation(async (name: CommandName) => {
      if (name === "get_settings") return makeSettings();
      if (name === "evaluate_profile") return slowEval.promise;
      return null;
    });

    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot());
    await store.start();
    const settingsView = new SettingsView(app, store);
    await settingsView.mount();

    (app.querySelector('[data-focus-key="nav-goal"]') as HTMLButtonElement).click();
    (app.querySelector('[data-focus-key="set-drinks-toggle"]') as HTMLButtonElement).click();
    (app.querySelector('[data-focus-key="set-food-toggle"]') as HTMLButtonElement).click();

    const drinksInput = app.querySelector("#set-drinks-ml") as HTMLInputElement;
    drinksInput.focus();
    drinksInput.value = "450";
    drinksInput.dispatchEvent(new Event("input"));

    settingsView.showExternalError("storage");
    const alertEl = app.querySelector('[role="alert"]');
    expect(alertEl?.textContent).toContain("Could not save or read local data. Try again.");
    expect(app.querySelector("#set-drinks-ml")).toBe(drinksInput);
    expect(document.activeElement).toBe(drinksInput);
    expect(drinksInput.value).toBe("450");

    // Late evaluation must also keep uncommitted food draft.
    const foodInput = app.querySelector("#set-food-ml") as HTMLInputElement;
    foodInput.value = "480";
    foodInput.dispatchEvent(new Event("input"));
    const sexSelect = app.querySelector("#set-sex") as HTMLSelectElement;
    sexSelect.value = "f";
    sexSelect.dispatchEvent(new Event("change"));
    slowEval.resolve({
      status: "partial",
      reason: "ready",
      totalMl: 2000,
      foodMl: 400,
      drinksMl: 0,
      pureMl: 1600,
      intervalMin: 140,
    });
    await flush();
    expect((app.querySelector("#set-food-ml") as HTMLInputElement).value).toBe("480");
    expect((app.querySelector("#set-drinks-ml") as HTMLInputElement).value).toBe("450");

    // Onboarding fault keeps focused age input mounted.
    const onbRoot = document.createElement("div");
    app.replaceChildren(onbRoot);
    const onbView = new OnboardingView(onbRoot, store);
    await onbView.mount();
    [...onbRoot.querySelectorAll("button")].find((b) => b.textContent?.trim() === "None of these")!.click();
    const ageInput = onbRoot.querySelector("#onb-age") as HTMLInputElement;
    ageInput.focus();
    ageInput.value = "29";
    ageInput.dispatchEvent(new Event("input"));
    onbView.showExternalError("storage");
    expect(onbRoot.querySelector("#onb-age")).toBe(ageInput);
    expect(document.activeElement).toBe(ageInput);
    expect(onbRoot.querySelector('[role="alert"]')?.textContent).toContain(
      "Could not save or read local data. Try again.",
    );

    // History edit fault keeps focused volume input mounted.
    const sampleEntry = {
      id: "e-fault",
      kind: "water" as const,
      label: null,
      ml: 250,
      occurredMs: new Date(2026, 11, 30, 12, 0, 0, 0).getTime(),
      zone: "America/Sao_Paulo",
      day: "2026-12-30",
    };
    mockCall.mockImplementation(async (name: CommandName, args?: { from: string; to: string }) => {
      if (name === "get_history" && args) return makeHistory(args.from, args.to, { entries: [sampleEntry] });
      return null;
    });
    const histRoot = document.createElement("div");
    app.replaceChildren(histRoot);
    const histView = new HistoryView(histRoot, store);
    await histView.mount();
    (histRoot.querySelector("button.entry-row") as HTMLButtonElement).click();
    const editMl = histRoot.querySelector("#edit-entry-ml") as HTMLInputElement;
    editMl.focus();
    editMl.value = "350";
    editMl.dispatchEvent(new Event("input"));
    histView.showExternalError("storage");
    expect(histRoot.querySelector("#edit-entry-ml")).toBe(editMl);
    expect(document.activeElement).toBe(editMl);
    expect(histRoot.querySelector('[role="alert"]')?.textContent).toContain(
      "Could not save or read local data. Try again.",
    );
  });

  it("Finding 3: tracks History week and month errors independently per range", async () => {
    const monthDeferred = deferred<History>();
    let failWeek = true;
    const sampleEntry = {
      id: "e-rec",
      kind: "water" as const,
      label: null,
      ml: 300,
      occurredMs: new Date(2026, 11, 30, 11, 0, 0, 0).getTime(),
      zone: "America/Sao_Paulo",
      day: "2026-12-30",
    };

    mockCall.mockImplementation(async (name: CommandName, args?: { from: string; to: string }) => {
      if (name === "get_history" && args) {
        if (args.from === "2026-12-24") {
          if (failWeek) throw "storage";
          return makeHistory(args.from, args.to, { entries: [sampleEntry], averageMl: 300 });
        }
        return monthDeferred.promise;
      }
      return null;
    });

    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot({ day: "2026-12-30" }));
    await store.start();
    const view = new HistoryView(app, store);
    const mountPromise = view.mount();
    await flush();

    // Month resolves after week rejected.
    monthDeferred.resolve(makeHistory("2026-12-01", "2026-12-31"));
    await mountPromise;

    // Week tab still shows the week storage error.
    expect(app.querySelector('[role="alert"]')?.textContent).toContain(
      "Could not save or read local data. Try again.",
    );

    // Month tab renders cleanly with no error.
    const monthTab = [...app.querySelectorAll('[role="tab"]')].find(
      (b) => b.textContent === "Month",
    ) as HTMLButtonElement;
    monthTab.click();
    expect(app.querySelector(".cal-grid")).not.toBeNull();
    expect(app.querySelector('[role="alert"]')).toBeNull();

    // Back on Week tab, error is still visible until week succeeds.
    const weekTab = [...app.querySelectorAll('[role="tab"]')].find(
      (b) => b.textContent === "Week",
    ) as HTMLButtonElement;
    weekTab.click();
    expect(app.querySelector('[role="alert"]')?.textContent).toContain(
      "Could not save or read local data. Try again.",
    );

    failWeek = false;
    view.onSnapshot();
    await flush();
    expect(app.querySelector('[role="alert"]')).toBeNull();
    expect(app.querySelector(".week-chart")).not.toBeNull();
  });

  it("Finding 5: guards wavy://panel registration with rollback and Retry", async () => {
    let activeListeners = 0;
    let panelSubCalls = 0;
    let panelHandler: ((panel: Events["wavy://panel"]) => void) | null = null;

    mockOn.mockImplementation(async (event: keyof Events, handler: (p: unknown) => void) => {
      if (event === "wavy://panel") {
        panelSubCalls += 1;
        if (panelSubCalls === 1) {
          throw "internal";
        }
        panelHandler = handler as (p: Events["wavy://panel"]) => void;
      }
      activeListeners += 1;
      let released = false;
      return () => {
        if (!released) {
          released = true;
          activeListeners -= 1;
        }
      };
    });
    mockCall.mockImplementation(async (name: CommandName) => {
      if (name === "get_snapshot") return makeSnapshot();
      if (name === "get_settings") return makeSettings();
      if (name === "get_history") return makeHistory("2026-12-24", "2026-12-30");
      return null;
    });

    window.history.replaceState(null, "", "/panel.html#settings");
    await import("./main");
    await flush();

    const app = document.getElementById("app")!;
    expect(app.textContent).toContain("Something unexpected happened. Try again.");
    expect(app.textContent).toContain("Try again");
    expect(activeListeners).toBe(0);

    [...app.querySelectorAll("button")].find((b) => b.textContent?.trim() === "Try again")!.click();
    await flush();
    expect(app.querySelector("h1")?.textContent).toBe("Settings");
    expect(activeListeners).toBe(3);

    panelHandler!("history");
    await flush();
    expect(app.querySelector("h1")?.textContent).toBe("History");
  });
});

describe("Audit 3 regressions — deduction drafts", () => {
  it("Finding 1: keeps typed 450 in Other drinks across eval rebuild, evaluates it, saves 450, and blocks empty/invalid Save", async () => {
    const slowEval = deferred<Evaluation>();
    const seenEvals: { foodMl: number | null; drinksMl: number | null }[] = [];
    let firstEval = true;

    mockCall.mockImplementation(
      async (name: CommandName, args?: { foodMl: number | null; drinksMl: number | null }) => {
        if (name === "get_settings") return makeSettings();
        if (name === "evaluate_profile" && args) {
          seenEvals.push({ foodMl: args.foodMl, drinksMl: args.drinksMl });
          if (firstEval) {
            firstEval = false;
            return slowEval.promise;
          }
          const foodMl = args.foodMl ?? 500;
          const drinksMl = args.drinksMl ?? 0;
          return {
            status: "partial",
            reason: "ready",
            totalMl: 2500,
            foodMl,
            drinksMl,
            pureMl: 2500 - foodMl - drinksMl,
            intervalMin: 120,
          };
        }
        if (name === "save_profile") return makeSnapshot();
        return null;
      },
    );

    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot());
    await store.start();
    const view = new SettingsView(app, store);
    await view.mount();

    (app.querySelector('[data-focus-key="nav-goal"]') as HTMLButtonElement).click();
    (app.querySelector('[data-focus-key="set-drinks-toggle"]') as HTMLButtonElement).click();

    // Start a pending eval via sex change, then type 450 without firing change.
    const sexSelect = app.querySelector("#set-sex") as HTMLSelectElement;
    sexSelect.value = "f";
    sexSelect.dispatchEvent(new Event("change"));

    const drinksInput = app.querySelector("#set-drinks-ml") as HTMLInputElement;
    drinksInput.value = "450";
    drinksInput.dispatchEvent(new Event("input"));

    slowEval.resolve({
      status: "partial",
      reason: "ready",
      totalMl: 2500,
      foodMl: 500,
      drinksMl: 0,
      pureMl: 2000,
      intervalMin: 120,
    });
    await flush();

    expect((app.querySelector("#set-drinks-ml") as HTMLInputElement).value).toBe("450");
    [...app.querySelectorAll("button")].find((b) => b.textContent?.trim() === "Save")!.click();
    await flush();

    expect(seenEvals.at(-1)).toEqual({ foodMl: 500, drinksMl: 450 });
    const saveCall = mockCall.mock.calls.find((c) => c[0] === "save_profile")?.[1];
    expect(saveCall.goal).toEqual({ method: "efsa2010-v1", foodMl: 500, drinksMl: 450 });

    // Empty Other drinks blocks Save with error.
    mockCall.mockClear();
    (app.querySelector('[data-focus-key="nav-goal"]') as HTMLButtonElement).click();
    (app.querySelector('[data-focus-key="set-drinks-toggle"]') as HTMLButtonElement).click();
    const drinks2 = app.querySelector("#set-drinks-ml") as HTMLInputElement;
    drinks2.value = "";
    drinks2.dispatchEvent(new Event("input"));
    [...app.querySelectorAll("button")].find((b) => b.textContent?.trim() === "Save")!.click();
    await flush();
    expect(mockCall.mock.calls.filter((c) => c[0] === "save_profile")).toHaveLength(0);
    expect(app.querySelector('[role="alert"]')?.textContent).toContain(
      "Check the entered values and try again.",
    );

    // Invalid negative From food blocks Save with error.
    (app.querySelector('[data-focus-key="set-food-toggle"]') as HTMLButtonElement).click();
    drinks2.value = "0";
    drinks2.dispatchEvent(new Event("input"));
    const food2 = app.querySelector("#set-food-ml") as HTMLInputElement;
    food2.value = "-5";
    food2.dispatchEvent(new Event("input"));
    [...app.querySelectorAll("button")].find((b) => b.textContent?.trim() === "Save")!.click();
    await flush();
    expect(mockCall.mock.calls.filter((c) => c[0] === "save_profile")).toHaveLength(0);
    expect(app.querySelector('[role="alert"]')?.textContent).toContain(
      "Check the entered values and try again.",
    );
  });

  it("Finding 2: cleared food field stays empty after eval rebuild and blocks Save in Settings and Onboarding", async () => {
    // Settings
    const slowSetEval = deferred<Evaluation>();
    mockCall.mockImplementation(async (name: CommandName) => {
      if (name === "get_settings") return makeSettings();
      if (name === "evaluate_profile") return slowSetEval.promise;
      if (name === "save_profile") return makeSnapshot();
      return null;
    });

    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot());
    await store.start();
    const settingsView = new SettingsView(app, store);
    await settingsView.mount();

    (app.querySelector('[data-focus-key="nav-goal"]') as HTMLButtonElement).click();
    (app.querySelector('[data-focus-key="set-food-toggle"]') as HTMLButtonElement).click();
    expect((app.querySelector("#set-food-ml") as HTMLInputElement).value).toBe("500");

    const sexSelect = app.querySelector("#set-sex") as HTMLSelectElement;
    sexSelect.value = "f";
    sexSelect.dispatchEvent(new Event("change"));

    const foodInput = app.querySelector("#set-food-ml") as HTMLInputElement;
    foodInput.value = "";
    foodInput.dispatchEvent(new Event("input"));

    slowSetEval.resolve({
      status: "partial",
      reason: "ready",
      totalMl: 2500,
      foodMl: 500,
      drinksMl: 0,
      pureMl: 2000,
      intervalMin: 120,
    });
    await flush();

    expect((app.querySelector("#set-food-ml") as HTMLInputElement).value).toBe("");
    [...app.querySelectorAll("button")].find((b) => b.textContent?.trim() === "Save")!.click();
    await flush();
    expect(mockCall.mock.calls.filter((c) => c[0] === "save_profile")).toHaveLength(0);
    expect(app.querySelector('[role="alert"]')?.textContent).toContain(
      "Check the entered values and try again.",
    );

    // Onboarding
    mockCall.mockClear();
    const slowOnbEval = deferred<Evaluation>();
    let onbEvalCount = 0;
    mockCall.mockImplementation(async (name: CommandName) => {
      if (name === "get_settings") return makeSettings();
      if (name === "evaluate_profile") {
        onbEvalCount += 1;
        if (onbEvalCount === 1) {
          return {
            status: "partial",
            reason: "ready",
            totalMl: 2500,
            foodMl: 500,
            drinksMl: 0,
            pureMl: 2000,
            intervalMin: 120,
          };
        }
        return slowOnbEval.promise;
      }
      if (name === "save_profile") return makeSnapshot();
      if (name === "request_notifications") return "granted";
      if (name === "close_window") return null;
      return null;
    });

    const onbRoot = document.createElement("div");
    app.replaceChildren(onbRoot);
    const onbView = new OnboardingView(onbRoot, store);
    await onbView.mount();

    [...onbRoot.querySelectorAll("button")].find((b) => b.textContent?.trim() === "None of these")!.click();
    (onbRoot.querySelector('[data-focus-key="onb-continue"]') as HTMLButtonElement).click();
    await flush();

    (onbRoot.querySelector('[data-focus-key="onb-food-row"]') as HTMLButtonElement).click();
    (onbRoot.querySelector('[data-focus-key="onb-drinks-row"]') as HTMLButtonElement).click();
    expect((onbRoot.querySelector("#onb-edit-food") as HTMLInputElement).value).toBe("500");

    const onbDrinks = onbRoot.querySelector("#onb-edit-drinks") as HTMLInputElement;
    onbDrinks.value = "100";
    onbDrinks.dispatchEvent(new Event("change"));

    const onbFood = onbRoot.querySelector("#onb-edit-food") as HTMLInputElement;
    onbFood.value = "";
    onbFood.dispatchEvent(new Event("input"));

    slowOnbEval.resolve({
      status: "partial",
      reason: "ready",
      totalMl: 2500,
      foodMl: 500,
      drinksMl: 100,
      pureMl: 1900,
      intervalMin: 120,
    });
    await flush();

    expect((onbRoot.querySelector("#onb-edit-food") as HTMLInputElement).value).toBe("");
    [...onbRoot.querySelectorAll("button")].find((b) => b.textContent?.includes("Use 1,900 ml"))!.click();
    await flush();
    expect(mockCall.mock.calls.filter((c) => c[0] === "save_profile")).toHaveLength(0);
    expect(onbRoot.querySelector('[role="alert"]')?.textContent).toContain(
      "Check the entered values and try again.",
    );
  });

  const deductionCases = [
    {
      name: "Settings Other drinks",
      surface: "settings" as const,
      toggleKey: "set-drinks-toggle",
      selector: "#set-drinks-ml",
      typedValue: "450",
      payloadKey: "drinksMl" as const,
    },
    {
      name: "Settings From food",
      surface: "settings" as const,
      toggleKey: "set-food-toggle",
      selector: "#set-food-ml",
      typedValue: "420",
      payloadKey: "foodMl" as const,
    },
    {
      name: "Onboarding Other drinks",
      surface: "onboarding" as const,
      toggleKey: "onb-drinks-row",
      siblingToggleKey: "onb-food-row",
      siblingSelector: "#onb-edit-food",
      siblingValue: "550",
      selector: "#onb-edit-drinks",
      typedValue: "350",
      payloadKey: "drinksMl" as const,
    },
    {
      name: "Onboarding From food",
      surface: "onboarding" as const,
      toggleKey: "onb-food-row",
      siblingToggleKey: "onb-drinks-row",
      siblingSelector: "#onb-edit-drinks",
      siblingValue: "100",
      selector: "#onb-edit-food",
      typedValue: "480",
      payloadKey: "foodMl" as const,
    },
  ];

  it.each(deductionCases)(
    "visible value equals saved payload after eval rebuild ($name)",
    async (tc) => {
      const pendingEval = deferred<Evaluation>();
      const evalCalls: { foodMl: number | null; drinksMl: number | null }[] = [];
      let evalIdx = 0;

      mockCall.mockImplementation(
        async (name: CommandName, args?: { foodMl: number | null; drinksMl: number | null }) => {
          if (name === "get_settings") return makeSettings();
          if (name === "evaluate_profile" && args) {
            evalIdx += 1;
            evalCalls.push({ foodMl: args.foodMl, drinksMl: args.drinksMl });
            const shouldDefer = tc.surface === "settings" ? evalIdx === 1 : evalIdx === 2;
            if (shouldDefer) return pendingEval.promise;
            const foodMl = args.foodMl ?? 500;
            const drinksMl = args.drinksMl ?? 0;
            return {
              status: "partial",
              reason: "ready",
              totalMl: 2500,
              foodMl,
              drinksMl,
              pureMl: 2500 - foodMl - drinksMl,
              intervalMin: 120,
            };
          }
          if (name === "save_profile") return makeSnapshot();
          if (name === "request_notifications") return "granted";
          if (name === "close_window") return null;
          return null;
        },
      );

      const app = document.getElementById("app")!;
      const { store } = makeStore(makeSnapshot());
      await store.start();

      if (tc.surface === "settings") {
        const view = new SettingsView(app, store);
        await view.mount();
        (app.querySelector('[data-focus-key="nav-goal"]') as HTMLButtonElement).click();
        (app.querySelector(`[data-focus-key="${tc.toggleKey}"]`) as HTMLButtonElement).click();

        const sexSelect = app.querySelector("#set-sex") as HTMLSelectElement;
        sexSelect.value = "f";
        sexSelect.dispatchEvent(new Event("change"));
      } else {
        const view = new OnboardingView(app, store);
        await view.mount();
        [...app.querySelectorAll("button")].find((b) => b.textContent?.trim() === "None of these")!.click();
        (app.querySelector('[data-focus-key="onb-continue"]') as HTMLButtonElement).click();
        await flush();

        (app.querySelector(`[data-focus-key="${tc.toggleKey}"]`) as HTMLButtonElement).click();
        (app.querySelector(`[data-focus-key="${tc.siblingToggleKey}"]`) as HTMLButtonElement).click();

        const sibling = app.querySelector(tc.siblingSelector!) as HTMLInputElement;
        sibling.value = tc.siblingValue!;
        sibling.dispatchEvent(new Event("change"));
      }

      const target = app.querySelector(tc.selector) as HTMLInputElement;
      target.value = tc.typedValue;
      target.dispatchEvent(new Event("input"));

      pendingEval.resolve({
        status: "partial",
        reason: "ready",
        totalMl: 2500,
        foodMl: 500,
        drinksMl: 0,
        pureMl: 2000,
        intervalMin: 120,
      });
      await flush();

      const visible = (app.querySelector(tc.selector) as HTMLInputElement).value;
      expect(visible).toBe(tc.typedValue);

      const submitBtn =
        tc.surface === "settings"
          ? [...app.querySelectorAll("button")].find((b) => b.textContent?.trim() === "Save")!
          : [...app.querySelectorAll("button")].find((b) => b.textContent?.startsWith("Use "))!;
      submitBtn.click();
      await flush();
      if (tc.surface === "onboarding") {
        [...app.querySelectorAll("button")].find((b) => b.textContent?.trim() === "Get started")!.click();
        await flush();
      }

      const saveCall = mockCall.mock.calls.find((c) => c[0] === "save_profile")?.[1];
      expect(saveCall.goal[tc.payloadKey]).toBe(Number(visible));
      expect(evalCalls.at(-1)?.[tc.payloadKey]).toBe(Number(visible));
    },
  );
});

describe("Keyboard accessibility — panel", () => {
  it("keeps focus on the selected History tab after arrow and click activation", async () => {
    const entry = {
      id: "week-entry", kind: "water" as const, label: null, ml: 250,
      occurredMs: new Date(2026, 11, 30, 12).getTime(),
      zone: "America/Sao_Paulo", day: "2026-12-30",
    };
    mockCall.mockImplementation(async (name: CommandName, range: { from: string; to: string }) =>
      name === "get_history" ? makeHistory(range.from, range.to, { entries: [entry] }) : null);
    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot());
    await store.start();
    const view = new HistoryView(app, store);
    await view.mount();

    const week = app.querySelector<HTMLButtonElement>('[role="tab"]')!;
    week.focus();
    week.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight" }));
    expect(document.activeElement).toBe(app.querySelector('[role="tab"][aria-selected="true"]'));
    expect(document.activeElement?.textContent).toBe("Month");
    const notices = app.querySelectorAll<HTMLButtonElement>('[role="tab"]')[2]!;
    notices.focus();
    notices.click();
    expect(document.activeElement).toBe(app.querySelector('[role="tab"][aria-selected="true"]'));
    expect(document.activeElement?.textContent).toBe("Notices");
  });

  it("gives other months one tab stop and synchronizes arrow selection with entries", async () => {
    const entry = {
      id: "nov-entry", kind: "water" as const, label: null, ml: 375,
      occurredMs: new Date(2026, 10, 2, 12).getTime(),
      zone: "America/Sao_Paulo", day: "2026-11-02",
    };
    mockCall.mockImplementation(async (name: CommandName, range: { from: string; to: string }) =>
      name === "get_history" ? makeHistory(range.from, range.to, { entries: [entry] }) : null);
    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot());
    await store.start();
    const view = new HistoryView(app, store);
    await view.mount();
    app.querySelectorAll<HTMLButtonElement>('[role="tab"]')[1]!.click();

    const previous = app.querySelector<HTMLButtonElement>('[data-focus-key="month-prev"]')!;
    previous.focus();
    previous.click();
    await flush();
    expect(document.activeElement).toBe(app.querySelector('[data-focus-key="month-prev"]'));
    const tabStops = () => [...app.querySelectorAll<HTMLButtonElement>(".cal-day[tabindex='0']")];
    expect(tabStops().map((button) => button.textContent)).toEqual(["1"]);

    tabStops()[0]!.focus();
    tabStops()[0]!.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight" }));
    expect(tabStops().map((button) => button.textContent)).toEqual(["2"]);
    expect(document.activeElement).toBe(tabStops()[0]);
    expect(tabStops()[0]!.getAttribute("aria-pressed")).toBe("true");
    expect(app.querySelector(".entry-row")?.textContent).toContain("375");
  });

  it.each([
    ["Sound", "save_preferences"],
    ["Open with the system", "set_autostart"],
  ] as const)("keeps focus on %s through the mutation", async (label, command) => {
    const mutation = deferred<Snapshot | boolean>();
    const settings = makeSettings();
    mockCall.mockImplementation(async (name: CommandName) => {
      if (name === command) {
        const result = await mutation.promise;
        settings.preferences.sound = false;
        return result;
      }
      if (name === "get_settings") return structuredClone(settings);
      return null;
    });
    const app = document.getElementById("app")!;
    const snap = makeSnapshot();
    const { store, push } = makeStore(snap);
    await store.start();
    const view = new SettingsView(app, store);
    store.subscribe(() => view.onSnapshot());
    await view.mount();

    const currentSwitch = () => app.querySelector<HTMLButtonElement>(`[role="switch"][aria-label="${label}"]`)!;
    expect(currentSwitch().hasAttribute("data-slide")).toBe(false);
    currentSwitch().focus();
    currentSwitch().click();
    expect(document.activeElement).toBe(currentSwitch());
    mutation.resolve(command === "set_autostart" ? false : makeSnapshot());
    await flush();
    expect(document.activeElement).toBe(currentSwitch());
    expect(currentSwitch().getAttribute("aria-checked")).toBe("false");
    expect(currentSwitch().getAttribute("data-slide")).toBe("");
    push({ ...snap });
    expect(currentSwitch().hasAttribute("data-slide")).toBe(false);
    push({ ...snap });
    expect(currentSwitch().hasAttribute("data-slide")).toBe(false);
  });
});

describe("Panel motion", () => {
  it("preserves the under-18 transition and heading focus past promise completion", async () => {
    mockCall.mockResolvedValue(makeSettings());
    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot());
    await store.start();
    await new OnboardingView(app, store).mount();

    app.querySelector<HTMLButtonElement>('[data-focus-key="health-none"]')!.click();
    const age = app.querySelector<HTMLInputElement>("#onb-age")!;
    age.value = "17";
    age.dispatchEvent(new Event("input"));
    const next = app.querySelector<HTMLButtonElement>('[data-focus-key="onb-continue"]')!;
    next.focus();
    next.click();
    const main = app.querySelector("main")!;
    expect(main.dataset.stepEnter).toBe("forward");
    expect(document.activeElement).toBe(main.querySelector("h1"));
    await flush();
    expect(app.querySelector("main")).toBe(main);
    expect(document.activeElement).toBe(main.querySelector("h1"));
  });

  it("preserves the synchronous calculation error fade and button focus", async () => {
    const settings = makeSettings();
    mockCall.mockImplementation(async (name: CommandName) =>
      name === "get_settings" ? settings : settings.evaluation,
    );
    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot());
    await store.start();
    await new OnboardingView(app, store).mount();

    app.querySelector<HTMLButtonElement>('[data-focus-key="health-none"]')!.click();
    app.querySelector<HTMLButtonElement>('[data-focus-key="onb-continue"]')!.click();
    await flush();
    app.querySelector<HTMLButtonElement>('[data-focus-key="onb-food-row"]')!.click();
    const food = app.querySelector<HTMLInputElement>("#onb-edit-food")!;
    food.value = "";
    food.dispatchEvent(new Event("input"));
    const useEstimate = () => app.querySelector<HTMLButtonElement>('[data-focus-key="onb-use-estimate"]')!;
    useEstimate().focus();
    useEstimate().click();
    const alert = app.querySelector('[role="alert"]')!;
    expect(alert.classList.contains("panel-message-enter")).toBe(true);
    expect(document.activeElement).toBe(useEstimate());
    await flush();
    expect(alert.classList.contains("panel-message-enter")).toBe(true);
    expect(document.activeElement).toBe(useEstimate());
  });

  it("enters onboarding steps in the navigation direction and leaves identical snapshots still", async () => {
    mockCall.mockResolvedValue(makeSettings());
    const app = document.getElementById("app")!;
    const snap = makeSnapshot();
    const { store, push } = makeStore(snap);
    await store.start();
    const view = new OnboardingView(app, store);
    store.subscribe((snapshot) => view.onSnapshot(snapshot));
    await view.mount();

    const stepMotion = () => app.querySelector("main")?.dataset.stepEnter;
    expect(stepMotion()).toBeUndefined();
    app.querySelector<HTMLButtonElement>('[data-focus-key="health-none"]')!.click();
    expect(stepMotion()).toBe("forward");
    push({ ...snap, locale: "pt-BR" });
    expect(stepMotion()).toBeUndefined();
    push({ ...snap, locale: "pt-BR" });
    expect(stepMotion()).toBeUndefined();

    app.querySelector<HTMLButtonElement>(".panel-footer .btn--secondary")!.click();
    expect(stepMotion()).toBe("back");
    view.render();
    expect(stepMotion()).toBeUndefined();
  });

  it("grows history bars on first show and on entering Week, but not on snapshots or day selection", async () => {
    const entry: History["entries"][number] = {
      id: "e1", day: "2026-12-30", occurredMs: 0, zone: "UTC", kind: "water", ml: 250, label: null,
    };
    mockCall.mockImplementation(async (_name, { from, to }) => makeHistory(from, to, { entries: [entry] }));
    const app = document.getElementById("app")!;
    const snap = makeSnapshot();
    const { store, push } = makeStore(snap);
    await store.start();
    const view = new HistoryView(app, store);
    store.subscribe(() => view.onSnapshot());
    await view.mount();

    const barsEnter = () => app.querySelector(".week-chart--enter");
    expect(barsEnter()).not.toBeNull();
    expect(barsEnter()?.querySelector<HTMLElement>(".week-day:last-child .week-day__fill")?.style.getPropertyValue("--bar-index")).toBe("6");
    push({ ...snap });
    await flush();
    expect(barsEnter()).toBeNull();
    push({ ...snap });
    await flush();
    expect(barsEnter()).toBeNull();

    const tabs = () => app.querySelectorAll<HTMLButtonElement>('[role="tab"]');
    tabs()[1]!.click();
    expect([...app.querySelectorAll("[data-arrival]")]).toEqual([tabs()[1]]);
    tabs()[1]!.click();
    expect(app.querySelector("[data-arrival]")).toBeNull();
    tabs()[2]!.click();
    expect([...app.querySelectorAll("[data-arrival]")]).toEqual([tabs()[2]]);
    push({ ...snap });
    await flush();
    expect(app.querySelector("[data-arrival]")).toBeNull();
    expect(barsEnter()).toBeNull();
    tabs()[0]!.click();
    expect(barsEnter()?.classList.contains("history-range-repeat")).toBe(true);
    app.querySelector<HTMLButtonElement>(".week-day")!.click();
    expect(barsEnter()).toBeNull();
  });

  it("fades a new Settings error without replaying it on snapshots or a locale change", async () => {
    mockCall.mockResolvedValue(makeSettings());
    const app = document.getElementById("app")!;
    const snap = makeSnapshot();
    const { store, push } = makeStore(snap);
    await store.start();
    const view = new SettingsView(app, store);
    store.subscribe(() => view.onSnapshot());
    await view.mount();

    view.showExternalError("storage");
    const alert = app.querySelector('[role="alert"]')!;
    expect(alert.classList.contains("panel-message-enter")).toBe(true);
    push({ ...snap });
    push({ ...snap });
    expect(app.querySelector('[role="alert"]')).toBe(alert);
    expect(alert.classList.contains("panel-message-enter")).toBe(false);
    push({ ...snap, locale: "pt-BR" });
    expect(alert.classList.contains("panel-message-enter")).toBe(false);
  });

  it("fades a new inline reminder result once across identical snapshots", async () => {
    mockCall.mockImplementation(async (name: CommandName) => {
      if (name === "get_settings") return makeSettings();
      return null;
    });
    const app = document.getElementById("app")!;
    const snap = makeSnapshot();
    const { store, push } = makeStore(snap);
    await store.start();
    const view = new SettingsView(app, store);
    store.subscribe(() => view.onSnapshot());
    await view.mount();

    const toast = () => app.querySelector(".status-toast");
    expect(toast()).toBeNull();
    app.querySelector<HTMLButtonElement>(".panel-footer .btn")!.click();
    await flush();
    expect(toast()?.classList.contains("panel-message-enter")).toBe(true);
    push({ ...snap });
    expect(toast()?.classList.contains("panel-message-enter")).toBe(false);
    push({ ...snap });
    expect(toast()?.classList.contains("panel-message-enter")).toBe(false);
  });
});

describe("Settings edits and restore", () => {
  const app = () => document.getElementById("app")!;
  const key = (name: string) => app().querySelector<HTMLButtonElement>(`[data-focus-key="${name}"]`)!;
  const button = (text: string) =>
    [...app().querySelectorAll("button")].find((b) => b.textContent?.includes(text));
  const saves = () => mockCall.mock.calls.filter(([name]) => name === "save_preferences")
    .map(([, args]) => args.preferences);

  async function open(commands: Partial<Record<CommandName, (args: any, settings: FullSettings) => unknown>>) {
    const settings = makeSettings();
    settings.preferences.checkUpdates = true;
    mockCall.mockImplementation(async (name: CommandName, args) => {
      if (commands[name]) return commands[name](args, settings);
      if (name === "get_settings") return structuredClone(settings);
      if (name === "save_preferences") settings.preferences = args.preferences;
      return makeSnapshot();
    });
    const { store, push } = makeStore(makeSnapshot());
    await store.start();
    const view = new SettingsView(app(), store);
    store.subscribe(() => view.onSnapshot());
    await view.mount();
    return { view, settings, push };
  }

  it("saves an edit while a check for updates runs", async () => {
    const check = deferred<null>();
    const { view } = await open({ check_updates: () => check.promise });
    key("check-now").click();
    key("check-now").click();
    expect(key("check-now").getAttribute("aria-disabled")).toBe("true");
    key("settings-updates").click();
    view.dispose();
    await flush();
    expect(saves()).toEqual([expect.objectContaining({ checkUpdates: false })]);
    expect(mockCall.mock.calls.filter(([name]) => name === "check_updates")).toHaveLength(1);
  });

  it.each([false, true])("sends queued edits after the view is gone (first save fails: %s)", async (fails) => {
    const gate = deferred<void>();
    let first = true;
    const { view, settings } = await open({
      save_preferences: async ({ preferences }) => {
        if (first) {
          first = false;
          await gate.promise;
          if (fails) throw "storage";
        }
        settings.preferences = preferences;
        return makeSnapshot();
      },
    });
    key("settings-sound").click();
    key("settings-updates").click();
    view.dispose();
    app().textContent = "History";
    gate.resolve();
    await flush();
    expect(saves()).toHaveLength(2);
    expect(settings.preferences).toMatchObject({ sound: fails, checkUpdates: false });
    expect(app().textContent).toBe("History");
  });

  it("keeps a finished save under a queued edit when the read after it fails", async () => {
    const gate = deferred<void>();
    let failRead = false;
    await open({
      get_settings: (_args, settings) => {
        if (failRead) {
          failRead = false;
          throw "storage";
        }
        return structuredClone(settings);
      },
      save_preferences: async ({ preferences }, settings) => {
        if (!saves()[1]) {
          await gate.promise;
          failRead = true;
        }
        settings.preferences = preferences;
        return makeSnapshot();
      },
    });
    key("settings-sound").click();
    key("settings-updates").click();
    gate.resolve();
    await flush();
    expect(saves()[1]).toMatchObject({ sound: false, checkUpdates: false });
  });

  it("bases an edit queued behind another task on what is stored by then", async () => {
    const gate = deferred<string>();
    const { view, settings } = await open({ request_notifications: () => gate.promise });
    settings.notifications = "unknown";
    await view.mount();
    key("notif-allow").click();
    key("settings-updates").click();
    view.dispose();
    settings.preferences = { ...settings.preferences, snoozeMin: 30 };
    gate.resolve("granted");
    await flush();
    expect(settings.preferences).toMatchObject({ snoozeMin: 30, checkUpdates: false });
  });

  it("retires a restore that succeeded even when the settings cannot be read", async () => {
    let broken = false;
    const { settings, push } = await open({
      preview_import: () => ({ token: "test", schemaVersion: 4, entries: 2 }),
      apply_import: () => {
        settings.preferences = { ...settings.preferences, snoozeMin: 30 };
        broken = true;
        return makeSnapshot();
      },
      get_settings: (_args, settings) => {
        if (broken) throw "storage";
        return structuredClone(settings);
      },
    });
    key("nav-data").click();
    button("Restore from JSON")!.click();
    await flush();
    button("Replace data")!.click();
    button("Replace data")!.click();
    await flush();
    push(makeSnapshot());
    expect(mockCall.mock.calls.filter(([name]) => name === "apply_import")).toHaveLength(1);
    expect(button("Replace data")).toBeUndefined();
    expect(app().querySelector(".back-btn")).toBeNull();
    broken = false;
    button("Try again")!.click();
    await flush();
    expect(button("Replace data")).toBeUndefined();
    app().querySelector<HTMLButtonElement>(".back-btn")!.click();
    key("settings-sound").click();
    await flush();
    expect(saves()).toEqual([expect.objectContaining({ snoozeMin: 30, sound: false })]);
  });

  it("shows no error while the restored settings load", async () => {
    const load = deferred<FullSettings>();
    let restored = false;
    const { settings, push } = await open({
      preview_import: () => ({ token: "test", schemaVersion: 4, entries: 2 }),
      apply_import: () => {
        restored = true;
        return makeSnapshot();
      },
      get_settings: (_args, settings) => restored ? load.promise : structuredClone(settings),
    });
    key("nav-data").click();
    button("Restore from JSON")!.click();
    await flush();
    button("Replace data")!.click();
    await flush();
    push(makeSnapshot());
    expect(button("Try again")).toBeUndefined();
    expect(button("Replace data")).toBeUndefined();
    load.resolve(settings);
    await flush();
    expect(app().textContent).toContain("Data restored");
  });
});

describe("Setup estimate", () => {
  it("offers no old goal after a new estimate fails, and can try again", async () => {
    const settings = makeSettings();
    let broken = false;
    mockCall.mockImplementation(async (name: CommandName) => {
      if (name === "get_settings") return settings;
      if (broken) throw "storage";
      return settings.evaluation;
    });
    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot());
    await store.start();
    await new OnboardingView(app, store).mount();
    const key = (name: string) => app.querySelector<HTMLButtonElement>(`[data-focus-key="${name}"]`)!;
    const goal = () => app.querySelector(".goal-display__num")!.textContent;
    key("health-none").click();
    key("onb-continue").click();
    await flush();
    expect(goal()).toBe("2,000");

    broken = true;
    key("onb-drinks-row").click();
    const drinks = app.querySelector<HTMLInputElement>("#onb-edit-drinks")!;
    drinks.value = "300";
    drinks.dispatchEvent(new Event("input"));
    drinks.dispatchEvent(new Event("change"));
    const expectNone = () => {
      expect(goal()).toBe("—");
      expect(key("onb-use-estimate").disabled).toBe(true);
      expect(key("onb-use-estimate").textContent).toBe("Use goal");
    };
    expectNone();
    await flush();
    expectNone();
    expect(app.querySelector('[role="alert"]')).not.toBeNull();

    key("onb-retry-estimate").focus();
    key("onb-retry-estimate").click();
    await flush();
    expectNone();
    expect(document.activeElement).toBe(key("onb-retry-estimate"));
    broken = false;
    key("onb-retry-estimate").click();
    await flush();
    expect(goal()).toBe("2,000");
    expect(key("onb-retry-estimate")).toBeNull();
    expect(document.activeElement).toBe(key("onb-use-estimate"));
    expect(key("onb-use-estimate").disabled).toBe(false);
  });
});
