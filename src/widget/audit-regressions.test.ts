import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Commands, Events, Snapshot } from "../shared/contract";

const mockCall = vi.fn();
const mockOn = vi.fn();

vi.mock("../shared/api", () => ({
  call: (...args: unknown[]) => mockCall(...args),
  on: (...args: unknown[]) => mockOn(...args),
}));

import { SnapshotStore } from "../shared/store";
import { WidgetController } from "./state";
import { WidgetView } from "./view";
import { Swell } from "./swell";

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
    openNoticeId: "n-1",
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

async function flush(): Promise<void> {
  for (let i = 0; i < 6; i += 1) {
    await Promise.resolve();
  }
}

beforeEach(() => {
  vi.resetModules();
  mockCall.mockReset();
  mockOn.mockReset();
  mockOn.mockImplementation(async () => () => {});
  document.body.innerHTML = `<div id="app"></div><div id="live"></div>`;
  let frameTime = 0;
  vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => {
    cb(frameTime += 16);
    return 0;
  });
});

it("starts dragging only on single left presses on non-interactive parts of the face", () => {
  const app = document.getElementById("app")!;
  const startDragging = vi.fn(async () => null);
  const controller = new WidgetController(new SnapshotStore(), {
    addEntry: vi.fn(),
    deleteEntry: vi.fn(),
    answerBreak: vi.fn(),
    snooze: vi.fn(),
    pause: vi.fn(),
    openPanel: vi.fn(),
    closeWindow: vi.fn(),
    startDragging,
  });
  new WidgetView(app, controller).render(makeSnapshot());

  const face = app.querySelector(".widget-face")!;
  expect(app.querySelector("[data-tauri-drag-region]")).toBeNull();
  function press(target: Element, button = 0, detail = 1) {
    const event = new MouseEvent("mousedown", { bubbles: true, cancelable: true, button, detail });
    target.dispatchEvent(event);
    return event.defaultPrevented;
  }

  expect(press(face)).toBe(true);
  expect(press(face.querySelector(".widget-amount")!)).toBe(true);
  expect(startDragging).toHaveBeenCalledTimes(2);

  expect(press(face.querySelector("button")!)).toBe(false);
  expect(press(face, 0, 2)).toBe(false);
  expect(press(face, 2)).toBe(false);
  expect(press(app.querySelector(".widget-drawer")!)).toBe(false);
  expect(startDragging).toHaveBeenCalledTimes(2);
});

describe("a silent weekend", () => {
  const monday = new Date(2027, 0, 4, 8, 0).getTime();
  function draw(overrides: Partial<Snapshot>): HTMLElement {
    const app = document.getElementById("app")!;
    const controller = new WidgetController(new SnapshotStore(), {
      addEntry: vi.fn(),
      deleteEntry: vi.fn(),
      answerBreak: vi.fn(),
      snooze: vi.fn(),
      pause: vi.fn(),
      openPanel: vi.fn(),
      closeWindow: vi.fn(),
    });
    new WidgetView(app, controller).render(
      makeSnapshot({ day: "2027-01-02", openNoticeId: null, nextMs: monday, ...overrides }),
    );
    return app;
  }

  it("says when reminders are back and still logs with one press", () => {
    const app = draw({ hold: "dayOff", messageId: "widget.dayOff.1" });
    expect(app.querySelector(".widget-status")!.textContent).toContain("Mon 08:00");
    expect(app.innerHTML).toContain("No reminders at the weekend. Next one on Monday at 08:00");
    expect(app.textContent).toContain("I don't work weekends.");
    expect(app.querySelector('[data-focus-key="primary-action"]')!.getAttribute("aria-label"))
      .toBe("Log 250 ml of water");
  });

  it("does not promise tomorrow when the goal is met before it", () => {
    expect(draw({ hold: "goalMet" }).querySelector(".widget-status")!.textContent).toContain("Mon 08:00");
    vi.useFakeTimers({ now: new Date(2027, 0, 3, 20, 0) });
    const sunday = draw({ hold: "goalMet", day: "2027-01-03" });
    vi.useRealTimers();
    expect([...sunday.querySelectorAll(".widget-status")].at(-1)!.textContent).toContain("Tomorrow");
  });

  it("names the day a pause ends", () => {
    const app = draw({ hold: "paused", paused: { untilMs: monday } });
    expect(app.textContent).toContain("Quiet until Mon 08:00.");
  });
});

describe("Audit regressions — widget (Findings 7, 8)", () => {
  it("Finding 7: preserves custom input focus across snapshot updates and restores More on Escape", async () => {
    const app = document.getElementById("app")!;
    let pushSnap: ((snap: Snapshot) => void) | null = null;
    const store = new SnapshotStore({
      getSnapshot: async () => makeSnapshot(),
      subscribe: async (h) => {
        pushSnap = h;
        return () => {};
      },
    });
    const controller = new WidgetController(store, {
      addEntry: async () => makeSnapshot(),
      deleteEntry: async () => makeSnapshot(),
      answerBreak: vi.fn(),
      snooze: async () => makeSnapshot(),
      pause: async () => makeSnapshot(),
      openPanel: async () => null,
      closeWindow: async () => null,
    });
    const view = new WidgetView(app, controller);
    store.subscribe((s) => view.render(s));
    controller.subscribe(() => {
      if (store.snapshot) view.render(store.snapshot);
    });
    await store.start();

    (app.querySelector(".btn-circle") as HTMLButtonElement).click();
    const customBtn = [...app.querySelectorAll(".volume-grid button")].at(-1) as HTMLButtonElement;
    customBtn.click();

    const input = app.querySelector("#widget-custom-ml") as HTMLInputElement;
    input.focus();
    input.value = "420";
    input.dispatchEvent(new Event("input"));

    pushSnap!(makeSnapshot({ pureMl: 1250 }));
    expect(document.activeElement).toBe(input);
    expect((app.querySelector("#widget-custom-ml") as HTMLInputElement).value).toBe("420");

    const type = app.querySelector<HTMLButtonElement>('[role="radio"][aria-checked="true"]')!;
    type.focus();
    type.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight" }));
    expect(document.activeElement).toBe(app.querySelector('[role="radio"][aria-checked="true"]'));
    expect(document.activeElement?.textContent).toBe("Other drink");

    // Escape from custom -> menu -> closed restores More button focus.
    await controller.handleEscape();
    await controller.handleEscape();
    expect(document.activeElement).toBe(app.querySelector(".btn-circle"));
  });

  it("Finding 8: renders and announces failed Pause, Snooze, Undo actions", async () => {
    const app = document.getElementById("app")!;
    const live = document.getElementById("live")!;
    const store = new SnapshotStore({
      getSnapshot: async () => makeSnapshot(),
      subscribe: async () => () => {},
    });
    const controller = new WidgetController(store, {
      addEntry: async () => makeSnapshot({ pureMl: 1250 }),
      deleteEntry: async () => {
        throw "storage";
      },
      answerBreak: vi.fn(),
      snooze: async () => {
        throw "storage";
      },
      pause: async () => {
        throw "storage";
      },
      openPanel: async () => null,
      closeWindow: async () => null,
      makeId: () => "id-1",
    });
    const view = new WidgetView(app, controller);
    store.subscribe((s) => view.render(s));
    controller.subscribe(() => {
      if (store.snapshot) view.render(store.snapshot);
    });
    await store.start();

    controller.setDrawer("pause");
    expect(app.querySelector('[data-focus-key="pause-30m"]')?.textContent).toBe("30 minutes");
    app.querySelector<HTMLButtonElement>('[data-focus-key="pause-until"]')!.click();
    expect(document.activeElement).toBe(app.querySelector("#pause-time"));
    const pause = () => app.querySelector<HTMLButtonElement>('[data-focus-key="pause-1h"]')!;
    pause().focus();
    pause().click();
    expect(document.activeElement).toBe(pause());
    await flush();
    expect(document.activeElement).toBe(pause());
    expect(app.textContent).toContain("Could not save or read local data. Try again.");
    expect(live.textContent).toContain("Could not save or read local data. Try again.");

    controller.setDrawer("menu");
    const snooze = () => app.querySelector<HTMLButtonElement>('[data-focus-key="snooze"]')!;
    snooze().focus();
    snooze().click();
    expect(document.activeElement).toBe(snooze());
    await flush();
    expect(document.activeElement).toBe(snooze());
    expect(app.textContent).toContain("Could not save or read local data. Try again.");

    await controller.log("water", 250);
    await controller.undo();
    expect(app.textContent).toContain("Could not save or read local data. Try again.");
  });

  it("Finding 8: displays and announces wavy://fault events received from the shell", async () => {
    let faultHandler: ((code: Events["wavy://fault"]) => void) | null = null;
    mockOn.mockImplementation(async (event: keyof Events, handler: (p: unknown) => void) => {
      if (event === "wavy://fault") faultHandler = handler as (c: Events["wavy://fault"]) => void;
      return () => {};
    });
    mockCall.mockImplementation(async (name: keyof Commands) => {
      if (name === "get_snapshot") return makeSnapshot();
      return null;
    });

    await import("./main");
    await flush();

    expect(faultHandler).not.toBeNull();
    faultHandler!("storage");
    await flush();

    expect(document.getElementById("app")?.textContent).toContain(
      "Could not save or read local data. Try again.",
    );
    expect(document.getElementById("live")?.textContent).toContain(
      "Could not save or read local data. Try again.",
    );
  });

  it("fits the window to the content, also when the system enlarges text", async () => {
    mockCall.mockImplementation(async (name: keyof Commands) =>
      name === "get_snapshot" ? makeSnapshot() : null,
    );
    let height = 600;
    const rect = vi
      .spyOn(Element.prototype, "getBoundingClientRect")
      .mockImplementation(() => ({ height }) as DOMRect);
    let resized = (): void => {};
    vi.stubGlobal("ResizeObserver", class {
      constructor(callback: () => void) { resized = callback; }
      observe(): void {}
    });

    await import("./main");
    await flush();
    resized();
    expect(document.body.classList.contains("is-taller")).toBe(false);
    height = 601;
    resized();
    expect(document.body.classList.contains("is-taller")).toBe(true);
    height = 150;
    resized();
    expect(document.body.classList.contains("is-taller")).toBe(false);

    // Text at 200% in Windows: half the CSS pixels in the same window. It is not a form.
    vi.stubGlobal("innerWidth", 165);
    height = 189;
    resized();
    expect(mockCall).toHaveBeenLastCalledWith("resize_widget", { height: 378, form: false });
    height = 301;
    resized();
    expect(document.body.classList.contains("is-taller")).toBe(true);

    rect.mockRestore();
    vi.unstubAllGlobals();
  });

  it("Finding 11: shows localized startup error and Retry on initial get_snapshot failure", async () => {
    let failFirst = true;
    mockCall.mockImplementation(async (name: keyof Commands) => {
      if (name === "get_snapshot") {
        if (failFirst) {
          failFirst = false;
          throw "storage";
        }
        return makeSnapshot({ pureMl: 750 });
      }
      return null;
    });

    await import("./main");
    await flush();

    const app = document.getElementById("app")!;
    expect(app.textContent).toContain("Try again");
    (app.querySelector("button") as HTMLButtonElement).click();
    await flush();
    expect(app.textContent).toContain("750");
  });
});

describe("Keyboard accessibility — widget", () => {
  it.each(["quick", "preset", "custom"])("keeps %s log focus while saving and transfers it to Undo", async (surface) => {
    const app = document.getElementById("app")!;
    let finishLog!: (snapshot: Snapshot) => void;
    const pendingLog = new Promise<Snapshot>((resolve) => { finishLog = resolve; });
    const addEntry = vi.fn(() => pendingLog);
    const store = new SnapshotStore({
      getSnapshot: async () => makeSnapshot(),
      subscribe: async () => () => {},
    });
    const controller = new WidgetController(store, {
      addEntry,
      deleteEntry: async () => makeSnapshot(),
      answerBreak: vi.fn(),
      snooze: async () => makeSnapshot(),
      pause: async () => makeSnapshot(),
      openPanel: async () => null,
      closeWindow: async () => null,
      makeId: () => "test-entry",
    });
    const view = new WidgetView(app, controller);
    store.subscribe((s) => view.render(s));
    controller.subscribe(() => view.render(store.snapshot!));
    await store.start();

    const primary = '[data-focus-key="primary-action"]';
    const log = surface === "quick" ? primary :
      surface === "preset" ? ".volume-grid button" : 'button[type="submit"]';
    if (surface !== "quick") controller.setDrawer("menu");
    if (surface === "custom") controller.setDrawer("custom");
    const action = () => app.querySelector<HTMLButtonElement>(log)!;
    action().focus();
    action().click();
    expect(addEntry).toHaveBeenCalledTimes(1);
    expect(document.activeElement).toBe(action());
    action().click();
    expect(addEntry).toHaveBeenCalledTimes(1);

    finishLog(makeSnapshot({ pureMl: 1250 }));
    await flush();
    expect(document.activeElement).toBe(app.querySelector(primary));
    expect(document.activeElement?.textContent).toBe("Undo");
    (document.activeElement as HTMLButtonElement).click();
    await flush();
    expect(document.activeElement).toBe(app.querySelector(primary));
    expect(document.activeElement?.textContent).toContain("250");
  });
});
it("animates only same-day water growth and keeps it going on an identical snapshot", () => {
  const app = document.getElementById("app")!;
  const controller = new WidgetController(new SnapshotStore(), {
    addEntry: vi.fn(),
    deleteEntry: vi.fn(),
    answerBreak: vi.fn(),
    snooze: vi.fn(),
    pause: vi.fn(),
    openPanel: vi.fn(),
    closeWindow: vi.fn(),
    startDragging: vi.fn(),
  });
  const view = new WidgetView(app, controller);
  const level = app.querySelector<HTMLElement>(".water-level")!;
  const animate = vi.fn((_frames: Keyframe[], _timing: number | KeyframeAnimationOptions) => ({ cancel: vi.fn() }));
  Object.defineProperty(level, "animate", { value: animate });
  // jsdom does not load the widget stylesheet in these view tests.
  level.style.transform = "translateY(var(--water-offset))";
  const rise = vi.spyOn(Swell.prototype, "rise").mockImplementation(() => {});
  vi.stubGlobal("DOMMatrix", class { m42 = 60; });

  view.render(makeSnapshot({ pureMl: 0 }));
  expect(animate).not.toHaveBeenCalled();
  const logged = makeSnapshot({ pureMl: 250 });
  controller.ui.justLogged = { id: "first", ml: 250 };
  view.render(logged);
  const amount = app.querySelector(".widget-amount");
  const message = app.querySelector(".widget-msg--logged");
  expect(amount).not.toBeNull();
  expect(message).not.toBeNull();
  expect(rise).toHaveBeenCalledTimes(1);
  expect(animate).not.toHaveBeenCalled();
  expect(app.querySelector(".pour")?.getAttribute("aria-hidden")).toBe("true");

  view.render({ ...logged });
  view.render({ ...logged, ignored: 1 });
  expect(app.querySelector(".widget-amount")).toBe(amount);
  expect(app.querySelector(".widget-msg")).toBe(message);
  expect(rise).toHaveBeenCalledTimes(1);

  controller.ui.justLogged = null;
  level.style.setProperty("--dur-move", ".52s");
  view.render(makeSnapshot({ pureMl: 0 }));
  expect(app.querySelector(".widget-msg--logged")).toBeNull();
  expect(animate).toHaveBeenCalledTimes(1);

  view.render(makeSnapshot({ day: "2026-12-31", pureMl: 250, locale: "pt-BR" }));
  expect(animate).toHaveBeenCalledTimes(1);
  expect(animate.mock.lastCall?.[1]).toMatchObject({ duration: 520 });

  level.style.setProperty("--dur-move", "520ms");
  view.render(makeSnapshot({ day: "2026-12-31", pureMl: 0 }));
  expect(animate.mock.lastCall?.[1]).toMatchObject({ duration: 520 });
  expect(rise).toHaveBeenCalledTimes(1);
  rise.mockRestore();
  vi.unstubAllGlobals();
});

it("keeps the approved resting levels from empty to full", () => {
  const app = document.getElementById("app")!;
  const controller = new WidgetController(new SnapshotStore(), {
    addEntry: vi.fn(),
    deleteEntry: vi.fn(),
    answerBreak: vi.fn(),
    snooze: vi.fn(),
    pause: vi.fn(),
    openPanel: vi.fn(),
    closeWindow: vi.fn(),
    startDragging: vi.fn(),
  });
  const view = new WidgetView(app, controller);
  const level = app.querySelector<HTMLElement>(".water-level")!;

  for (const [pureMl, offset] of [
    [0, "calc(100% + 4px)"],
    [250, "calc(87.5% - 10px)"],
    [1000, "calc(50% - 10px)"],
    [2000, "-24px"],
    [0, "calc(100% + 4px)"],
  ] as const) {
    view.render(makeSnapshot({ pureMl }));
    expect(level.style.getPropertyValue("--water-offset")).toBe(offset);
    expect(level.hasAttribute("data-filled")).toBe(pureMl > 0);
  }
});

it("only celebrates a new goal status and animates drawer navigation in either direction", () => {
  const app = document.getElementById("app")!;
  const controller = new WidgetController(new SnapshotStore(), {
    addEntry: vi.fn(),
    deleteEntry: vi.fn(),
    answerBreak: vi.fn(),
    snooze: vi.fn(),
    pause: vi.fn(),
    openPanel: vi.fn(),
    closeWindow: vi.fn(),
    startDragging: vi.fn(),
  });
  const view = new WidgetView(app, controller);
  const atGoal = makeSnapshot({ hold: "goalMet", pureMl: 2000 });
  view.render(atGoal);
  expect(app.querySelector("[data-arrival]")).toBeNull();

  view.render(makeSnapshot());
  // A snapshot may arrive before a successful retry clears the prior error.
  controller.ui.failedEntry = { id: "retry", kind: "water", ml: 1000, label: null, occurredMs: null };
  view.render(atGoal);
  expect(app.querySelector("[data-arrival]")).toBeNull();
  controller.ui.failedEntry = null;
  view.render({ ...atGoal });
  const check = app.querySelector("[data-arrival]");
  expect(check).not.toBeNull();
  view.render({ ...atGoal });
  expect(app.querySelector("[data-arrival]")).toBe(check);
  view.render({ ...atGoal, locale: "pt-BR" });
  expect(app.querySelector("[data-arrival]")).toBeNull();

  const drawer = app.querySelector<HTMLElement>(".widget-drawer")!;
  controller.setDrawer("menu");
  view.render(atGoal);
  expect(drawer.dataset.entrance).toBe("forward");
  controller.setDrawer("custom");
  view.render(atGoal);
  expect(drawer.dataset.entrance).toBe("forward");
  const input = drawer.querySelector("input");
  view.render({ ...atGoal });
  expect(drawer.querySelector("input")).toBe(input);

  controller.setDrawer("menu");
  view.render(atGoal);
  expect(drawer.dataset.entrance).toBe("back");
  controller.setDrawer("pause");
  view.render(atGoal);
  expect(drawer.dataset.entrance).toBe("forward");
  controller.setDrawer("closed");
  view.render(atGoal);
  expect(drawer.dataset.entrance).toBeUndefined();
  expect(drawer.hidden).toBe(true);
});

it.each([true, false])("keeps counting through log renders (event first: %s)", (eventFirst) => {
  const frames: FrameRequestCallback[] = [];
  const frame = (time: number) => frames.splice(0).forEach((cb) => cb(time));
  vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => {
    frames.push(cb);
    return 1;
  });
  const app = document.getElementById("app")!;
  const controller = new WidgetController(new SnapshotStore(), {
    addEntry: vi.fn(), deleteEntry: vi.fn(), answerBreak: vi.fn(), snooze: vi.fn(), pause: vi.fn(),
    openPanel: vi.fn(), closeWindow: vi.fn(), startDragging: vi.fn(),
  });
  const view = new WidgetView(app, controller);
  const before = makeSnapshot({ pureMl: 250 });
  const after = makeSnapshot({ pureMl: 500 });
  view.render(before);
  controller.ui.pending = true;
  view.render(before);
  if (eventFirst) view.render(after);
  controller.ui.justLogged = { id: "log", ml: 250 };
  controller.ui.pending = false;
  view.render(after);
  const heading = app.querySelector<HTMLElement>("h1")!;
  expect(heading.getAttribute("aria-label")).toBe("500");
  frame(1);
  expect(heading.dataset.digits).toBe("250");
  frame(700);
  const middle = Number(heading.dataset.digits);
  expect(middle).toBeGreaterThan(250);
  expect(middle).toBeLessThan(500);
  view.render({ ...after });
  expect(app.querySelector("h1")).toBe(heading);
  frame(1280);
  expect(heading.dataset.digits).toBeDefined();
  frame(1281);
  expect(heading.dataset.digits).toBeUndefined();
  expect(heading.textContent).toBe("500");
});

it("drops water on a new log even without a goal to fill", () => {
  document.body.innerHTML = '<div id="app"></div>';
  const app = document.getElementById("app")!;
  const deps = { addEntry: vi.fn(), deleteEntry: vi.fn(), answerBreak: vi.fn(), snooze: vi.fn(),
    pause: vi.fn(), openPanel: vi.fn(), closeWindow: vi.fn(), startDragging: vi.fn() };
  const view = new WidgetView(app, new WidgetController(new SnapshotStore(), deps));
  for (const mode of ["noGoal", "passive"] as const) {
    view.renderLoading();
    view.render(makeSnapshot({ mode, goalMl: null, pureMl: 0 }));
    expect(app.querySelector(".pour")).toBeNull();
    view.render(makeSnapshot({ mode, goalMl: null, pureMl: 250 }));
    expect(app.querySelector(".pour")?.closest("[hidden]")).toBeNull();
    expect(app.querySelector(".pour")).not.toBeNull();
    expect(app.querySelector<HTMLElement>(".water")!.hidden).toBe(true);
  }
});
