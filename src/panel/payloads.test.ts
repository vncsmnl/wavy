import { preferences as defaultPreferences } from "../shared/fixtures";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type {
  Commands,
  Evaluation,
  FullSettings,
  GoalInput,
  PermissionState,
  Preferences,
  Profile,
  Snapshot,
} from "../shared/contract";

const mockCall = vi.fn();
const mockOn = vi.fn();

vi.mock("../shared/api", () => ({
  call: (...args: unknown[]) => mockCall(...args),
  on: (...args: unknown[]) => mockOn(...args),
}));

import { SnapshotStore } from "../shared/store";
import { OnboardingView } from "./onboarding";
import { SettingsView } from "./settings";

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

function makeSnapshot(overrides: Partial<Snapshot> = {}): Snapshot {
  return {
    day: "2026-12-30",
    pureMl: 0,
    otherMl: 0,
    goalMl: null,
    mode: "noGoal",
    hold: null,
    nextMs: null,
    paused: null,
    level: 3,
    ignored: 0,
    messageId: "widget.noGoal.1",
    openNoticeId: null,
    waterDueNow: false,
    nextBreak: null,
    openBreak: null,
    intervalMin: 120,
    quickMl: 250,
    snoozeMin: 10,
    breakSound: false,
    availableUpdate: null,
    onboarded: false,
    locale: "en",
    theme: "system",
    ...overrides,
  };
}

function makeSettings(overrides: Partial<FullSettings> = {}): FullSettings {
  return {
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
    goal: null,
    evaluation: {
      status: "insufficient",
      reason: "notAsked",
      totalMl: null,
      foodMl: null,
      drinksMl: null,
      pureMl: null,
      intervalMin: null,
    },
    autostart: false,
    notifications: "unknown",
    tray: true,
    version: "0.1.0",
    ...overrides,
  };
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
  return { store, push: (s: Snapshot) => listener?.(s) };
}

function clickButton(root: Element, label: string): void {
  const btn = [...root.querySelectorAll("button")].find(
    (b) => b.textContent?.trim() === label,
  ) as HTMLButtonElement | undefined;
  if (!btn) throw new Error(`Button not found: ${label}`);
  btn.click();
}

function clickRadio(root: Element, label: string): void {
  const btn = [...root.querySelectorAll('[role="radio"]')].find(
    (b) => b.textContent?.trim() === label,
  ) as HTMLButtonElement | undefined;
  if (!btn) throw new Error(`Radio not found: ${label}`);
  btn.click();
}

beforeEach(() => {
  vi.resetModules();
  mockCall.mockReset();
  mockOn.mockReset();
  mockOn.mockImplementation(async () => () => {});
  document.body.innerHTML = `<div id="app"></div><div id="live"></div>`;
  window.history.replaceState(null, "", "/panel.html#onboarding");
});

describe("Onboarding & Settings DOM payloads (Finding 13)", () => {
  const onboardingCases: {
    name: string;
    setup: (app: HTMLElement) => void | Promise<void>;
    evalResult?: Evaluation;
    notifPerm?: PermissionState;
    expectedProfile: Partial<Profile>;
    expectedGoal: GoalInput;
    expectNotifCall: boolean;
    expectDeniedNotice?: boolean;
  }[] = [
    {
      name: "skipped age routes to manual goal with age null",
      setup: (app) => {
        clickButton(app, "None of these");
        clickRadio(app, "Male");
        clickRadio(app, "No");
        clickButton(app, "Continue");
      },
      evalResult: {
        status: "insufficient",
        reason: "missingData",
        totalMl: null,
        foodMl: null,
        drinksMl: null,
        pureMl: null,
        intervalMin: null,
      },
      expectedProfile: { age: null, sex: "m", screening: "no", heat: "moderate", activity: "moderate" },
      expectedGoal: { method: "manual", pureMl: 1800 },
      expectNotifCall: true,
    },
    {
      name: "skipped sex routes to manual goal with sex null",
      setup: (app) => {
        clickButton(app, "None of these");
        const age = app.querySelector("#onb-age") as HTMLInputElement;
        age.value = "30";
        age.dispatchEvent(new Event("input"));
        clickRadio(app, "Skip");
        clickRadio(app, "No");
        clickButton(app, "Continue");
      },
      evalResult: {
        status: "insufficient",
        reason: "missingData",
        totalMl: null,
        foodMl: null,
        drinksMl: null,
        pureMl: null,
        intervalMin: null,
      },
      expectedProfile: { age: 30, sex: null, screening: "no", heat: "moderate", activity: "moderate" },
      expectedGoal: { method: "manual", pureMl: 1800 },
      expectNotifCall: true,
    },
    {
      name: "heat yes sends hot/high and manual goal",
      setup: (app) => {
        clickButton(app, "None of these");
        const age = app.querySelector("#onb-age") as HTMLInputElement;
        age.value = "28";
        age.dispatchEvent(new Event("input"));
        clickRadio(app, "Female");
        clickRadio(app, "Yes");
        clickButton(app, "Continue");
      },
      evalResult: {
        status: "insufficient",
        reason: "outsideReference",
        totalMl: null,
        foodMl: null,
        drinksMl: null,
        pureMl: null,
        intervalMin: null,
      },
      expectedProfile: { age: 28, sex: "f", screening: "no", heat: "hot", activity: "high" },
      expectedGoal: { method: "manual", pureMl: 1800 },
      expectNotifCall: true,
    },
    {
      name: "not sure routes to passive with goal off and skips notifications",
      setup: (app) => {
        clickButton(app, "Not sure");
      },
      expectedProfile: { screening: "unsure", professionalMl: null },
      expectedGoal: { method: "off" },
      expectNotifCall: false,
    },
    {
      name: "checked condition sends screening yes without condition index and skips notifications",
      setup: (app) => {
        const box = app.querySelector("#health-check-4") as HTMLInputElement;
        box.checked = true;
        box.dispatchEvent(new Event("change"));
        clickButton(app, "Continue without estimate");
        const prof = app.querySelector("#onb-professional-ml") as HTMLInputElement;
        prof.value = "1200";
        prof.dispatchEvent(new Event("input"));
      },
      expectedProfile: { screening: "yes", professionalMl: 1200 },
      expectedGoal: { method: "off" },
      expectNotifCall: false,
    },
    {
      name: "typed age under 18 routes to passive with goal off and skips notifications",
      setup: (app) => {
        clickButton(app, "None of these");
        const age = app.querySelector("#onb-age") as HTMLInputElement;
        age.value = "15";
        age.dispatchEvent(new Event("input"));
        clickButton(app, "Continue");
      },
      expectedProfile: { age: 15, screening: "no" },
      expectedGoal: { method: "off" },
      expectNotifCall: false,
    },
    {
      name: "denied notification permission at finish shows the notice before the optional breaks step",
      setup: (app) => {
        clickButton(app, "None of these");
        const age = app.querySelector("#onb-age") as HTMLInputElement;
        age.value = "30";
        age.dispatchEvent(new Event("input"));
        clickRadio(app, "Male");
        clickRadio(app, "No");
        clickButton(app, "Continue");
      },
      evalResult: {
        status: "partial",
        reason: "ready",
        totalMl: 2500,
        foodMl: 500,
        drinksMl: 0,
        pureMl: 2000,
        intervalMin: 120,
      },
      notifPerm: "denied",
      expectedProfile: { age: 30, sex: "m", screening: "no" },
      expectedGoal: { method: "efsa2010-v1", foodMl: 500, drinksMl: 0 },
      expectNotifCall: true,
      expectDeniedNotice: true,
    },
  ];

  it.each(onboardingCases)("$name", async (tc) => {
    mockCall.mockImplementation(async (name: keyof Commands) => {
      if (name === "get_settings") return makeSettings();
      if (name === "evaluate_profile") return tc.evalResult;
      if (name === "save_profile") return makeSnapshot({ onboarded: true });
      if (name === "request_notifications") return tc.notifPerm ?? "granted";
      if (name === "close_window") return null;
      return null;
    });

    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot());
    await store.start();
    const view = new OnboardingView(app, store);
    await view.mount();

    await tc.setup(app);
    await flush();

    if (tc.expectedGoal.method === "off") {
      clickButton(app, "Continue");
    } else if (tc.expectedGoal.method === "manual") {
      clickButton(app, "Use goal");
    } else {
      clickButton(app, "Use 2,000 ml");
    }
    await flush();

    if (tc.expectDeniedNotice) {
      expect(app.textContent).toContain("Notifications are off");
      expect(mockCall.mock.calls.filter((c) => c[0] === "close_window")).toHaveLength(0);
      clickButton(app, "Continue");
      await flush();
    }
    expect(app.textContent).toContain("Want a nudge for anything else?");
    expect([...app.querySelectorAll('[role="switch"]')].map((node) => node.getAttribute("aria-checked")))
      .toEqual(["false", "false", "false"]);
    clickButton(app, "Get started");
    await flush();

    const saveCall = mockCall.mock.calls.find((c) => c[0] === "save_profile")?.[1];
    expect(saveCall.profile).toMatchObject(tc.expectedProfile);
    expect(Object.keys(saveCall.profile)).not.toContain("healthBoxes");
    expect(saveCall.goal).toEqual(tc.expectedGoal);

    const notifCalls = mockCall.mock.calls.filter((c) => c[0] === "request_notifications");
    expect(notifCalls.length).toBe(tc.expectNotifCall ? 1 : 0);

    expect(mockCall.mock.calls.filter((c) => c[0] === "close_window")).toHaveLength(1);
  });

  it.each([
    ["en", "Check now", "Version 0.5.1 available…"],
    ["pt-BR", "Verificar agora", "Versão 0.5.1 disponível…"],
  ] as const)("checks manually with automatic checks off in %s", async (locale, check, available) => {
    const settings = makeSettings();
    settings.preferences.checkUpdates = false;
    mockCall.mockImplementation(async (name: keyof Commands) =>
      name === "get_settings" ? settings : name === "check_updates" ? "0.5.1" : null);
    const app = document.getElementById("app")!;
    const { store, push } = makeStore(makeSnapshot({ locale, onboarded: true }));
    await store.start();
    await new SettingsView(app, store).mount();
    expect(app.querySelector(".settings-updates [role=status]")).toBeNull();
    expect(app.textContent?.split(settings.version)).toHaveLength(2);
    clickButton(app, check);
    push(makeSnapshot({ locale, onboarded: true, availableUpdate: "0.5.1" }));
    await flush();
    clickButton(app, available);
    expect(mockCall.mock.calls.some(([name]) => name === "open_update")).toBe(true);
  });

  it.each([false, true])("reports a manual check result (offline %s)", async (offline) => {
    mockCall.mockImplementation(async (name: keyof Commands) => {
      if (name === "get_settings") return makeSettings();
      if (offline && name === "check_updates") throw "unsupported";
      return null;
    });
    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot({ onboarded: true }));
    await store.start();
    await new SettingsView(app, store).mount();
    app.querySelector<HTMLButtonElement>('[data-focus-key="check-now"]')!.focus();
    clickButton(app, "Check now");
    expect(document.activeElement?.getAttribute("aria-disabled")).toBe("true");
    await flush();
    expect(document.activeElement?.getAttribute("data-focus-key")).toBe("check-now");
    expect(app.textContent).toContain(offline ? "Could not check" : "Up to date");
  });

  it("queues switches, selects and nested reminder edits behind a save", async () => {
    const settings = makeSettings();
    settings.preferences.breaks.eyes.alert = "quiet";
    const checkUpdates = !settings.preferences.checkUpdates;
    const gate = deferred<void>();
    mockCall.mockImplementation(async (name, args) => {
      if (name === "get_settings") return settings;
      if (name === "save_preferences") {
        await gate.promise;
        settings.preferences = args.preferences;
      }
      return makeSnapshot();
    });
    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot());
    await store.start();
    await new SettingsView(app, store).mount();
    const click = (key: string) => app.querySelector<HTMLButtonElement>(`[data-focus-key="${key}"]`)!.click();
    const choose = (id: string, value: string) => {
      const select = app.querySelector<HTMLSelectElement>("#" + id)!;
      select.value = value;
      select.dispatchEvent(new Event("change"));
    };
    click("settings-sound");
    click("settings-updates");
    choose("set-snooze", "20");
    click("nav-reminders");
    click("reminders-eyes-notify");
    choose("reminder-interval-eyes", "45");
    click("reminders-move-quiet");
    gate.resolve();
    await flush();
    expect(settings.preferences).toMatchObject({
      sound: false, checkUpdates, snoozeMin: 20,
      breaks: { eyes: { alert: "notify", everyMin: 45 }, move: { alert: "quiet" } },
    });
  });

  it("keeps partial sleep typing while wake saves", async () => {
    mockCall.mockImplementation(async (name) => name === "get_settings" ? makeSettings() : makeSnapshot());
    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot());
    await store.start();
    await new SettingsView(app, store).mount();
    app.querySelector<HTMLButtonElement>('[data-focus-key="set-wake-toggle"]')!.click();
    const wake = app.querySelector<HTMLInputElement>("#set-wake")!;
    wake.value = "08:00";
    wake.dispatchEvent(new Event("change"));
    const sleep = app.querySelector<HTMLInputElement>("#set-sleep")!;
    sleep.focus();
    sleep.value = "22";
    sleep.dispatchEvent(new Event("input"));
    await flush();
    expect((document.activeElement as HTMLInputElement).value).toBe("22");
  });

  it("refreshes both hour ranges after restore", async () => {
    const settings = makeSettings();
    mockCall.mockImplementation(async (name) => {
      if (name === "get_settings") return settings;
      if (name === "preview_import") return { token: "test", schemaVersion: 4, entries: 2 };
      if (name === "apply_import") settings.preferences = {
        ...settings.preferences, wakeMin: 480, sleepMin: 1320,
        weekend: { mode: "own", wakeMin: 600, sleepMin: 1380 },
      };
      return makeSnapshot();
    });
    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot());
    await store.start();
    await new SettingsView(app, store).mount();
    clickButton(app, "Your data");
    clickButton(app, "Restore from JSON");
    await flush();
    clickButton(app, "Replace data");
    await flush();
    app.querySelector<HTMLButtonElement>(".back-btn")!.click();
    app.querySelector<HTMLButtonElement>('[data-focus-key="set-wake-toggle"]')!.click();
    expect([...app.querySelectorAll<HTMLInputElement>(".row-expand .time-input")].map(i => i.value))
      .toEqual(["08:00", "22:00", "10:00", "23:00"]);
  });

  it("keeps Until open after a preset finishes and saves custom glass on Enter", async () => {
    mockCall.mockImplementation(async (name) => name === "get_settings" ? makeSettings() : makeSnapshot());
    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot());
    await store.start();
    await new SettingsView(app, store).mount();
    const select = app.querySelector<HTMLSelectElement>("#set-pause")!;
    expect(select.options[select.options.length - 1]!.value).toBe("until");
    for (const value of ["30m", "until"]) {
      select.value = value;
      select.dispatchEvent(new Event("change"));
    }
    await flush();
    expect(app.querySelector<HTMLInputElement>("#pause-time")!.form!.hidden).toBe(false);
    const quick = app.querySelector<HTMLSelectElement>("#set-quick")!;
    quick.value = "custom";
    quick.dispatchEvent(new Event("change"));
    const input = app.querySelector<HTMLInputElement>("#quick-ml")!;
    input.value = "330";
    input.dispatchEvent(new Event("input"));
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter" }));
    await flush();
    expect(mockCall).toHaveBeenCalledWith("save_preferences", {
      preferences: expect.objectContaining({ quickMl: 330 }),
    });
  });

  it("offers a short pause and submits a local deadline only on confirmation", async () => {
    mockCall.mockImplementation(async (name: keyof Commands) =>
      name === "get_settings" ? makeSettings() : makeSnapshot());
    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot());
    await store.start();
    await new SettingsView(app, store).mount();
    const select = app.querySelector<HTMLSelectElement>("#set-pause")!;
    expect(select.querySelector('[value="30m"]')?.textContent).toBe("30 minutes");
    select.value = "until";
    select.dispatchEvent(new Event("change"));
    const input = app.querySelector<HTMLInputElement>("#pause-time")!;
    expect(document.activeElement).toBe(input);
    input.value = "00:00";
    input.dispatchEvent(new Event("input"));
    expect(mockCall.mock.calls.some(([name]) => name === "pause")).toBe(false);
    input.form!.requestSubmit();
    await flush();
    expect(mockCall).toHaveBeenCalledWith("pause", { duration: { untilMs: expect.any(Number) } });
  });

  it("keeps drafts across pushes and errors and closes Until on Escape or a preset", async () => {
    mockCall.mockImplementation(async (name: keyof Commands) => {
      if (name === "get_settings") return makeSettings();
      throw "storage";
    });
    const app = document.getElementById("app")!;
    const { store, push } = makeStore(makeSnapshot());
    await store.start();
    const view = new SettingsView(app, store);
    await view.mount();
    store.subscribe(() => view.onSnapshot());
    const choose = (id: string, value: string) => {
      const select = app.querySelector<HTMLSelectElement>("#" + id)!;
      select.value = value;
      select.dispatchEvent(new Event("change"));
    };
    const time = () => app.querySelector<HTMLInputElement>("#pause-time")!;
    const glass = () => app.querySelector<HTMLInputElement>("#quick-ml")!;
    choose("set-quick", "custom");
    glass().value = "330";
    glass().dispatchEvent(new Event("input"));
    choose("set-pause", "until");
    time().value = "00:00";
    time().dispatchEvent(new Event("input"));
    time().form!.querySelector("button")!.focus();
    push(makeSnapshot({ pureMl: 250 }));
    expect(time().form!.hidden).toBe(false);
    expect(time().value).toBe("00:00");
    time().form!.requestSubmit();
    await flush();
    expect(time().value).toBe("00:00");
    expect(time().form!.hidden).toBe(false);
    expect(glass().value).toBe("330");
    expect(glass().closest(".field")!.hasAttribute("hidden")).toBe(false);
    time().focus();
    time().dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    expect(time().form!.hidden).toBe(true);
    expect(document.activeElement?.id).toBe("set-pause");
    app.querySelector<HTMLButtonElement>('[data-focus-key="nav-reminders"]')!.focus();
    push(makeSnapshot({ pureMl: 500 }));
    expect(time().form!.hidden).toBe(true);
    choose("set-pause", "until");
    choose("set-pause", "30m");
    await flush();
    expect(time().form!.hidden).toBe(true);
    expect(mockCall).toHaveBeenCalledWith("pause", { duration: "30m" });
  });

  it("queues the glass after the pressed control starts a save", async () => {
    const settings = makeSettings();
    let finish!: () => void;
    mockCall.mockImplementation(async (name: keyof Commands) => {
      if (name === "get_settings") return settings;
      if (name === "save_preferences" && settings.preferences.snoozeMin === 10) {
        await new Promise<void>((resolve) => { finish = resolve; });
        settings.preferences.snoozeMin = 20;
      }
      return makeSnapshot();
    });
    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot());
    await store.start();
    await new SettingsView(app, store).mount();
    const select = app.querySelector<HTMLSelectElement>("#set-quick")!;
    select.value = "custom";
    select.dispatchEvent(new Event("change"));
    const input = app.querySelector<HTMLInputElement>("#quick-ml")!;
    input.value = "330";
    input.dispatchEvent(new Event("input"));
    const snooze = app.querySelector<HTMLSelectElement>("#set-snooze")!;
    snooze.dispatchEvent(new Event("pointerdown", { bubbles: true }));
    input.dispatchEvent(new Event("change"));
    snooze.focus();
    snooze.dispatchEvent(new Event("pointerup", { bubbles: true }));
    snooze.value = "20";
    snooze.dispatchEvent(new Event("change"));
    await new Promise((resolve) => setTimeout(resolve, 0));
    finish();
    await flush();
    expect(mockCall).toHaveBeenCalledWith("save_preferences", {
      preferences: { ...settings.preferences, snoozeMin: 20, quickMl: 330 },
    });
  });

  it("shows the engine interval and saves only valid custom glasses", async () => {
    const settings = makeSettings();
    mockCall.mockImplementation(async (name: keyof Commands) =>
      name === "get_settings" ? settings : makeSnapshot());
    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot({ mode: "active", goalMl: 2200, intervalMin: 125 }));
    await store.start();
    await new SettingsView(app, store).mount();
    expect(app.textContent).toContain("About every 2 h 5 min");
    const select = app.querySelector<HTMLSelectElement>("#set-quick")!;
    select.value = "custom";
    select.dispatchEvent(new Event("change"));
    const input = app.querySelector<HTMLInputElement>("#quick-ml")!;
    expect(document.activeElement).toBe(input);
    for (const value of ["", "0", "1.5", "5001"]) {
      input.value = value;
      input.dispatchEvent(new Event("change"));
    }
    expect(mockCall.mock.calls.some(([name]) => name === "save_preferences")).toBe(false);
    input.value = "330";
    input.dispatchEvent(new Event("change"));
    await flush();
    expect(mockCall).toHaveBeenCalledWith("save_preferences", {
      preferences: { ...settings.preferences, quickMl: 330 },
    });
  });

  it("keeps every preference field and the stored interval when enabling a break", async () => {
    const settings = makeSettings();
    settings.preferences.breaks = {
      ...settings.preferences.breaks,
      eyes: { alert: "off", everyMin: 90 },
    };
    mockCall.mockImplementation(async (name: keyof Commands) => {
      if (name === "get_settings") return settings;
      if (name === "save_preferences") return makeSnapshot();
      return null;
    });
    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot());
    await store.start();
    await new SettingsView(app, store).mount();
    app.querySelector<HTMLButtonElement>('[data-focus-key="nav-reminders"]')!.click();
    app.querySelector<HTMLButtonElement>('[data-focus-key="reminders-eyes-quiet"]')!.click();
    await flush();
    expect(mockCall).toHaveBeenCalledWith("save_preferences", {
      preferences: {
        ...settings.preferences,
        breaks: { ...settings.preferences.breaks, eyes: { alert: "quiet", everyMin: 90 } },
      },
    });
  });

  it("offers own hours or silence at the weekend, and keeps the other preferences", async () => {
    let stored = makeSettings();
    const saved: Preferences[] = [];
    let refuse = false;
    mockCall.mockImplementation(async (name: keyof Commands, args: unknown) => {
      if (name === "get_settings") return stored;
      if (name === "save_preferences") {
        if (refuse) throw "unsafeGoal";
        const { preferences } = args as Commands["save_preferences"][0];
        saved.push(preferences);
        stored = { ...stored, preferences };
        return makeSnapshot();
      }
      return null;
    });
    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot());
    await store.start();
    await new SettingsView(app, store).mount();
    const before = stored.preferences;
    const row = () => app.querySelector<HTMLSelectElement>("#set-weekend")!;
    const choose = async (mode: string): Promise<void> => {
      row().value = mode;
      row().dispatchEvent(new Event("change"));
      await flush();
    };
    expect(row().value).toBe("same");
    expect(row().selectedOptions[0]!.textContent).toBe("Same as weekdays");
    expect(app.querySelector("#set-weekend-wake")).toBeNull();

    await choose("own");
    expect(saved.at(-1)).toEqual({ ...before, weekend: { mode: "own", wakeMin: 420, sleepMin: 1380 } });
    const wake = app.querySelector<HTMLInputElement>("#set-weekend-wake")!;
    expect(wake.value).toBe("07:00");
    expect(app.querySelector('label[for="set-weekend-wake"]')!.textContent).toBe("Wake up at the weekend");
    wake.value = "10:00";
    wake.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter" }));
    await flush();
    expect(saved.at(-1)).toEqual({ ...before, weekend: { mode: "own", wakeMin: 600, sleepMin: 1380 } });
    expect(app.querySelector<HTMLInputElement>("#set-weekend-wake")!.value).toBe("10:00");

    await choose("off");
    expect(saved.at(-1)).toEqual({ ...before, weekend: { mode: "off" } });
    expect(app.querySelector("#set-weekend-wake")).toBeNull();

    // A refused choice shows why and goes back to what is stored.
    refuse = true;
    await choose("same");
    expect(row().value).toBe("off");
    expect(app.querySelector(".panel-error-box")?.textContent).toContain("waking hours");
  });

  it("reports a refused break test without changing preferences", async () => {
    const settings = makeSettings();
    settings.preferences.breaks = {
      ...settings.preferences.breaks,
      eyes: { alert: "quiet", everyMin: 30 },
    };
    mockCall.mockImplementation(async (name: keyof Commands) => {
      if (name === "get_settings") return settings;
      if (name === "test_break") return { status: "failed" };
      return null;
    });
    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot());
    await store.start();
    await new SettingsView(app, store).mount();
    app.querySelector<HTMLButtonElement>('[data-focus-key="nav-reminders"]')!.click();
    app.querySelector<HTMLButtonElement>('[data-focus-key="try-eyes"]')!.click();
    await flush();
    expect(mockCall).toHaveBeenCalledWith("test_break", { kind: "eyes" });
    expect(app.querySelector(".panel-error-box")?.textContent).toBeTruthy();
    expect(app.querySelector(".status-toast")).toBeNull();
    expect(mockCall.mock.calls.some(([name]) => name === "save_preferences")).toBe(false);
  });

  it("changes active profile to unsure, sends goal off, keeps professional note, and cancels reminders in store", async () => {
    const activeSettings = makeSettings({
      profile: {
        age: 30,
        sex: "m",
        weightG: null,
        heightMm: null,
        activity: "moderate",
        heat: "moderate",
        screening: "no",
        professionalMl: 1300,
      },
      goal: {
        id: "g-1",
        effectiveDay: "2026-12-01",
        method: "efsa2010-v1",
        pureMl: 2000,
        totalMl: 2500,
        foodMl: 500,
        drinksMl: 0,
        createdMs: Date.now(),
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
      notifications: "granted",
    });

    mockCall.mockImplementation(async (name: keyof Commands) => {
      if (name === "get_settings") return activeSettings;
      if (name === "evaluate_profile") {
        return {
          status: "insufficient",
          reason: "unsure",
          totalMl: null,
          foodMl: null,
          drinksMl: null,
          pureMl: null,
          intervalMin: null,
        };
      }
      if (name === "save_profile") {
        return makeSnapshot({ mode: "passive", goalMl: null, nextMs: null, openNoticeId: null, onboarded: true });
      }
      return null;
    });

    const app = document.getElementById("app")!;
    const { store } = makeStore(
      makeSnapshot({ mode: "active", goalMl: 2000, nextMs: Date.now() + 3600_000, onboarded: true }),
    );
    await store.start();
    const view = new SettingsView(app, store);
    await view.mount();

    (app.querySelector('[data-focus-key="nav-goal"]') as HTMLButtonElement).click();
    const health = app.querySelector("#set-health") as HTMLSelectElement;
    health.value = "unsure";
    health.dispatchEvent(new Event("change"));
    await flush();

    const profInput = app.querySelector("#set-prof-ml") as HTMLInputElement;
    expect(profInput.value).toBe("1300");

    clickButton(app, "Save");
    await flush();

    const saveCall = mockCall.mock.calls.find((c) => c[0] === "save_profile")?.[1];
    expect(saveCall.profile.screening).toBe("unsure");
    expect(saveCall.profile.professionalMl).toBe(1300);
    expect(saveCall.goal).toEqual({ method: "off" });
    expect(store.snapshot?.mode).toBe("passive");
    expect(store.snapshot?.nextMs).toBeNull();
  });

  it("Finding 10: ignores duplicate rapid Continue clicks and preserves wake draft on same-locale snapshot", async () => {
    const evalDef = deferred<Evaluation>();
    mockCall.mockImplementation(async (name: keyof Commands) => {
      if (name === "get_settings") return makeSettings();
      if (name === "evaluate_profile") return evalDef.promise;
      return null;
    });

    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot({ locale: "en" }));
    await store.start();
    const view = new OnboardingView(app, store);
    await view.mount();

    clickButton(app, "None of these");
    const age = app.querySelector("#onb-age") as HTMLInputElement;
    age.value = "30";
    age.dispatchEvent(new Event("input"));
    clickRadio(app, "Male");
    clickRadio(app, "No");

    // Open wake/sleep editor and modify without committing change event yet.
    const wakeToggle = app.querySelector('[data-focus-key="onb-wake-toggle"]') as HTMLButtonElement;
    wakeToggle.click();
    const wakeInput = app.querySelector("#onb-wake") as HTMLInputElement;
    wakeInput.value = "06:30";
    wakeInput.dispatchEvent(new Event("input"));

    // Same-locale snapshot must not reset the in-progress draft.
    view.updateLocale("en");
    expect((app.querySelector("#onb-wake") as HTMLInputElement).value).toBe("06:30");

    // Rapid double Continue fires only 1 evaluation.
    const continueBtn = app.querySelector('[data-focus-key="onb-continue"]') as HTMLButtonElement;
    continueBtn.click();
    continueBtn.click();
    expect(mockCall.mock.calls.filter((c) => c[0] === "evaluate_profile")).toHaveLength(1);
    expect((app.querySelector('[data-focus-key="onb-continue"]') as HTMLButtonElement).disabled).toBe(true);

    evalDef.resolve({
      status: "partial",
      reason: "ready",
      totalMl: 2500,
      foodMl: 500,
      drinksMl: 0,
      pureMl: 2000,
      intervalMin: 120,
    });
    await flush();
    expect(app.querySelector("h1")?.textContent).toBe("Your water goal");
  });

  it("Finding 11: shows retry button on startup failure in panel and errors on Settings Allow", async () => {
    let failFirst = true;
    mockCall.mockImplementation(async (name: keyof Commands) => {
      if (name === "get_snapshot") {
        if (failFirst) {
          failFirst = false;
          throw "storage";
        }
        return makeSnapshot({ onboarded: true });
      }
      if (name === "get_settings") return makeSettings({ notifications: "unknown" });
      if (name === "request_notifications") throw "permissionDenied";
      return null;
    });

    window.history.replaceState(null, "", "/panel.html#settings");
    await import("./main");
    await flush();

    expect(document.getElementById("app")?.textContent).toContain(
      "Could not save or read local data. Try again.",
    );
    clickButton(document.getElementById("app")!, "Try again");
    await flush();
    expect(document.getElementById("app")?.querySelector("h1")?.textContent).toBe("Settings");

    clickButton(document.getElementById("app")!, "Allow");
    await flush();
    expect(document.getElementById("app")?.textContent).toContain("Permission denied by the system.");
  });

  it("Finding 12: preserves exact 450 ml drinks and edits both food and drinks deductions in Settings", async () => {
    const customSettings = makeSettings({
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
      goal: {
        id: "g-1",
        effectiveDay: "2026-12-01",
        method: "efsa2010-v1",
        pureMl: 1550,
        totalMl: 2500,
        foodMl: 500,
        drinksMl: 450,
        createdMs: Date.now(),
      },
      evaluation: {
        status: "partial",
        reason: "ready",
        totalMl: 2500,
        foodMl: 500,
        drinksMl: 450,
        pureMl: 1550,
        intervalMin: 140,
      },
      notifications: "granted",
    });

    mockCall.mockImplementation(async (name: keyof Commands, args?: { foodMl?: number; drinksMl?: number }) => {
      if (name === "get_settings") return customSettings;
      if (name === "evaluate_profile") {
        const foodMl = args?.foodMl ?? 500;
        const drinksMl = args?.drinksMl ?? 0;
        return {
          status: "partial",
          reason: "ready",
          totalMl: 2500,
          foodMl,
          drinksMl,
          pureMl: 2500 - foodMl - drinksMl,
          intervalMin: 140,
        };
      }
      if (name === "save_profile") return makeSnapshot({ onboarded: true, mode: "active", goalMl: 1400 });
      return null;
    });

    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot({ onboarded: true, mode: "active", goalMl: 1550 }));
    await store.start();
    const view = new SettingsView(app, store);
    await view.mount();

    (app.querySelector('[data-focus-key="nav-goal"]') as HTMLButtonElement).click();
    expect(app.querySelector('[data-focus-key="set-drinks-toggle"]')?.textContent).toContain("450 ml");

    (app.querySelector('[data-focus-key="set-drinks-toggle"]') as HTMLButtonElement).click();
    const drinksInput = app.querySelector("#set-drinks-ml") as HTMLInputElement;
    expect(drinksInput.value).toBe("450");
    drinksInput.value = "500";
    drinksInput.dispatchEvent(new Event("change"));
    await flush();

    (app.querySelector('[data-focus-key="set-food-toggle"]') as HTMLButtonElement).click();
    const foodInput = app.querySelector("#set-food-ml") as HTMLInputElement;
    foodInput.value = "600";
    foodInput.dispatchEvent(new Event("change"));
    await flush();

    clickButton(app, "Save");
    await flush();

    const saveCall = mockCall.mock.calls.find((c) => c[0] === "save_profile")?.[1];
    expect(saveCall.goal).toEqual({ method: "efsa2010-v1", foodMl: 600, drinksMl: 500 });
  });

  it.each([
    ["off", true],
    ["quiet", false],
    ["notify", false],
  ] as const)("offers break sound for the eye countdown when eyes are %s", async (alert, disabled) => {
    const base = makeSettings();
    const breaks = { ...base.preferences.breaks, eyes: { alert, everyMin: 30 } };
    mockCall.mockImplementation(async (name: keyof Commands) =>
      name === "get_settings" ? { ...base, preferences: { ...base.preferences, breaks } } : null);
    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot({ onboarded: true }));
    await store.start();
    await new SettingsView(app, store).mount();
    app.querySelector<HTMLButtonElement>('[data-focus-key="nav-reminders"]')!.click();
    expect(app.querySelector<HTMLButtonElement>('[data-focus-key="reminders-sound"]')!.getAttribute("aria-disabled")).toBe(disabled ? "true" : null);
  });

  it("says on the last onboarding step where Wavy lives and that it opens at sign-in", async () => {
    mockCall.mockImplementation(async (name: keyof Commands) =>
      name === "get_settings" ? makeSettings({ tray: false }) : null);
    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot());
    await store.start();
    await new OnboardingView(app, store).mount();
    clickButton(app, "Not sure");
    clickButton(app, "Continue");
    await flush();
    const note = app.querySelector(".note")?.textContent;
    expect(note).toContain("app menu");
    expect(note).toContain("opens when you sign in");
  });

  it("hides Quit Wavy in Settings when tray is true", async () => {
    mockCall.mockImplementation(async (name: keyof Commands) => {
      if (name === "get_settings") return makeSettings({ tray: true });
      return null;
    });

    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot({ onboarded: true }));
    await store.start();
    const view = new SettingsView(app, store);
    await view.mount();

    expect(app.querySelector('[data-focus-key="settings-quit"]')).toBeNull();
    expect(app.textContent).not.toContain("Quit Wavy");
  });

  it("shows Quit Wavy in Settings when tray is false and calls quit", async () => {
    mockCall.mockImplementation(async (name: keyof Commands) => {
      if (name === "get_settings") return makeSettings({ tray: false });
      return null;
    });

    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot({ onboarded: true }));
    await store.start();
    const view = new SettingsView(app, store);
    await view.mount();

    const quitBtn = app.querySelector('[data-focus-key="settings-quit"]') as HTMLButtonElement | null;
    expect(quitBtn).not.toBeNull();
    expect(quitBtn?.textContent).toBe("Quit Wavy");
    quitBtn?.click();
    await flush();

    expect(mockCall).toHaveBeenCalledWith("quit");
  });

  it("shows a running timed pause as its own selected option and keeps all pause choices selectable", async () => {
    const untilMs = new Date(2026, 11, 30, 15, 30, 0, 0).getTime();
    const tomorrowMs = new Date(2026, 11, 31, 7, 0, 0, 0).getTime();
    mockCall.mockImplementation(async (name: keyof Commands, args?: { duration?: string }) => {
      if (name === "get_settings") return makeSettings();
      if (name === "pause") {
        if (args?.duration === "tomorrow") return makeSnapshot({ onboarded: true, hold: "paused", paused: { untilMs: tomorrowMs } });
        if (args?.duration === "forever") return makeSnapshot({ onboarded: true, hold: "paused", paused: { untilMs: null } });
        if (args?.duration === "off") return makeSnapshot({ onboarded: true, hold: null, paused: null });
        return makeSnapshot({ onboarded: true, hold: "paused", paused: { untilMs } });
      }
      return null;
    });

    const app = document.getElementById("app")!;
    const { store } = makeStore(makeSnapshot({ onboarded: true, hold: "paused", paused: { untilMs } }));
    await store.start();
    const view = new SettingsView(app, store);
    await view.mount();

    const select = () => app.querySelector<HTMLSelectElement>("#set-pause")!;
    const options = () => [...select().options].map((o) => ({ value: o.value, label: o.textContent }));

    expect(select().value).toBe("current");
    expect(options()).toEqual([
      { value: "current", label: "Until 15:30" },
      { value: "off", label: "Off" },
      { value: "30m", label: "30 minutes" },
      { value: "1h", label: "1 hour" },
      { value: "2h", label: "2 hours" },
      { value: "tomorrow", label: "Until tomorrow" },
      { value: "forever", label: "Until I resume" },
      { value: "until", label: "Until…" },
    ]);

    // Selecting the running pause entry itself is a no-op.
    select().value = "current";
    select().dispatchEvent(new Event("change"));
    await flush();
    expect(mockCall.mock.calls.filter((c) => c[0] === "pause")).toHaveLength(0);

    // Selecting "Until tomorrow" during a timed pause works and sends duration: "tomorrow".
    select().value = "tomorrow";
    select().dispatchEvent(new Event("change"));
    await flush();
    expect(mockCall).toHaveBeenCalledWith("pause", { duration: "tomorrow" });
    expect(select().selectedOptions[0]?.textContent).toBe("Until 07:00");
    expect(options().some((o) => o.value === "tomorrow" && o.label === "Until tomorrow")).toBe(true);

    // Switching to forever drops the timed entry and selects "forever".
    select().value = "forever";
    select().dispatchEvent(new Event("change"));
    await flush();
    expect(mockCall).toHaveBeenCalledWith("pause", { duration: "forever" });
    expect(select().value).toBe("forever");
    expect(options().map((o) => o.value)).toEqual(["off", "30m", "1h", "2h", "tomorrow", "forever", "until"]);

    // Switching to off keeps all choices with "off" selected.
    select().value = "off";
    select().dispatchEvent(new Event("change"));
    await flush();
    expect(mockCall).toHaveBeenCalledWith("pause", { duration: "off" });
    expect(select().value).toBe("off");
    expect(options().map((o) => o.value)).toEqual(["off", "30m", "1h", "2h", "tomorrow", "forever", "until"]);
  });
});
