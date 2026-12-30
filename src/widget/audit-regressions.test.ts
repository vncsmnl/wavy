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
    quickMl: 250,
    snoozeMin: 10,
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
  vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => {
    cb(0);
    return 0;
  });
});

it("starts dragging only on single left presses on non-interactive parts of the face", () => {
  const app = document.getElementById("app")!;
  const startDragging = vi.fn(async () => null);
  const controller = new WidgetController(new SnapshotStore(), {
    addEntry: vi.fn(),
    deleteEntry: vi.fn(),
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
