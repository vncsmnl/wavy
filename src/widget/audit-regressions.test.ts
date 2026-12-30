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

    await controller.pause("1h");
    expect(app.textContent).toContain("Could not save or read local data. Try again.");
    expect(live.textContent).toContain("Could not save or read local data. Try again.");

    await controller.snooze();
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
