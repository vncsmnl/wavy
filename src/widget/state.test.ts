import { afterEach, describe, expect, it, vi } from "vitest";
import type { NewEntry, Snapshot } from "../shared/contract";
import { SnapshotStore } from "../shared/store";
import { secondaryVolumes, WidgetController } from "./state";

function makeSnap(pureMl: number): Snapshot {
  return {
    day: "2026-12-30",
    pureMl,
    otherMl: 0,
    goalMl: 2000,
    mode: "active",
    hold: null,
    nextMs: null,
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
  };
}

function makeHarness(overrides: Partial<{
  addEntry: (entry: NewEntry) => Promise<Snapshot>;
  deleteEntry: (id: string) => Promise<Snapshot>;
  closeWindow: () => Promise<null>;
  undoMs: number;
}> = {}) {
  let seq = 0;
  const store = new SnapshotStore({
    getSnapshot: async () => makeSnap(1000),
    subscribe: async () => () => {},
  });
  const addEntry = vi.fn(overrides.addEntry ?? (async () => makeSnap(1250)));
  const deleteEntry = vi.fn(overrides.deleteEntry ?? (async () => makeSnap(1000)));
  const closeWindow = vi.fn(overrides.closeWindow ?? (async () => null));
  const controller = new WidgetController(store, {
    addEntry,
    deleteEntry,
    answerBreak: vi.fn(),
    snooze: async () => makeSnap(1000),
    pause: async () => makeSnap(1000),
    openPanel: async () => null,
    closeWindow,
    makeId: () => `id-${++seq}`,
    undoMs: overrides.undoMs ?? 10_000,
  });
  return { store, controller, addEntry, deleteEntry, closeWindow };
}

afterEach(() => {
  vi.useRealTimers();
});

describe("WidgetController", () => {
  it("closes the pause drawer after a chosen deadline succeeds", async () => {
    const { controller } = makeHarness();
    controller.setDrawer("pause");
    await controller.pause({ untilMs: Date.now() + 60_000 });
    expect(controller.ui.drawer).toBe("closed");
    expect(controller.ui.statusNotice).toBe("paused");
  });

  it("prevents double-click logging while an entry is pending", async () => {
    let resolveAdd!: (snap: Snapshot) => void;
    const { controller, addEntry } = makeHarness({
      addEntry: () =>
        new Promise<Snapshot>((res) => {
          resolveAdd = res;
        }),
    });

    const p1 = controller.log("water", 250);
    expect(controller.ui.pending).toBe(true);
    const p2 = controller.log("water", 250);
    expect(await p2).toBe(false);
    expect(addEntry).toHaveBeenCalledTimes(1);

    resolveAdd(makeSnap(1250));
    expect(await p1).toBe(true);
    expect(controller.ui.pending).toBe(false);
  });

  it("retries a failed save using the exact same id", async () => {
    const seenIds: string[] = [];
    const { controller, addEntry } = makeHarness({
      addEntry: async (entry) => {
        seenIds.push(entry.id);
        if (seenIds.length === 1) throw "storage";
        return makeSnap(1250);
      },
    });

    const ok1 = await controller.log("water", 250);
    expect(ok1).toBe(false);
    expect(controller.ui.errorCode).toBe("storage");
    expect(controller.ui.failedEntry?.id).toBe("id-1");

    const ok2 = await controller.retry();
    expect(ok2).toBe(true);
    expect(seenIds).toEqual(["id-1", "id-1"]);
    expect(addEntry).toHaveBeenCalledTimes(2);
    expect(controller.ui.failedEntry).toBeNull();
  });

  it("undoes the created entry id and expires after 10 seconds", async () => {
    vi.useFakeTimers();
    const { controller, deleteEntry } = makeHarness();

    await controller.log("water", 250);
    expect(controller.ui.justLogged).toEqual({ id: "id-1", ml: 250 });

    const undone = await controller.undo();
    expect(undone).toBe(true);
    expect(deleteEntry).toHaveBeenCalledWith("id-1");
    expect(controller.ui.justLogged).toBeNull();

    await controller.log("water", 250);
    expect(controller.ui.justLogged?.id).toBe("id-2");
    vi.advanceTimersByTime(10_000);
    expect(controller.ui.justLogged).toBeNull();
  });

  it("handles Escape from form to menu to compact to close_window", async () => {
    const { controller, closeWindow } = makeHarness();
    controller.setDrawer("custom");

    await controller.handleEscape();
    expect(controller.ui.drawer).toBe("menu");
    expect(closeWindow).not.toHaveBeenCalled();

    await controller.handleEscape();
    expect(controller.ui.drawer).toBe("closed");
    expect(closeWindow).not.toHaveBeenCalled();

    await controller.handleEscape();
    expect(closeWindow).toHaveBeenCalledTimes(1);
  });

  it("excludes the quick volume from secondary presets", () => {
    expect(secondaryVolumes(250)).toEqual([150, 350, 500, 750, 1000]);
    expect(secondaryVolumes(500)).toEqual([150, 250, 350, 750, 1000]);
  });
});
