import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { BreakResponse, OpenBreak, Snapshot } from "../shared/contract";
import { snapshot } from "../shared/fixtures";
import { SnapshotStore } from "../shared/store";
import { WidgetController } from "./state";
import { WidgetView } from "./view";

const eyes: OpenBreak = {
  id: "eyes-1",
  kind: "eyes",
  messageId: "break.eyes.soft.1",
  canSnooze: true,
};

const move: OpenBreak = {
  id: "move-1",
  kind: "move",
  messageId: "break.moveEyes.sharp.2",
  canSnooze: true,
};

async function mount(overrides: Partial<Snapshot> = {}) {
  const initial: Snapshot = {
    ...snapshot,
    hold: null,
    paused: null,
    mode: "passive",
    goalMl: null,
    intervalMin: 120,
    quickMl: 400,
    openBreak: eyes,
    ...overrides,
  };
  let push: (snapshot: Snapshot) => void = () => {};
  const store = new SnapshotStore({
    getSnapshot: async () => initial,
    subscribe: async (listener) => {
      push = listener;
      return () => {};
    },
  });
  const answer = vi.fn(async (_id: string, _response: BreakResponse) => ({ ...initial, openBreak: null }));
  const controller = new WidgetController(store, {
    addEntry: vi.fn(),
    deleteEntry: vi.fn(),
    answerBreak: answer,
    snooze: vi.fn(),
    pause: vi.fn(),
    openPanel: vi.fn(),
    closeWindow: vi.fn(),
  });
  const view = new WidgetView(document.getElementById("app")!, controller);
  const render = () => {
    if (store.snapshot) view.render(store.snapshot);
  };
  store.subscribe(render);
  controller.subscribe(render);
  await store.start();
  const button = (key: string) => view.root.querySelector<HTMLButtonElement>(`[data-focus-key="${key}"]`)!;
  return { root: view.root, answer, button, push, initial, controller };
}

describe("Widget breaks", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    document.body.innerHTML = '<div id="app"></div><div id="live"></div>';
  });

  afterEach(() => vi.useRealTimers());

  it("shows combined copy in diary mode and sends Done once for the displayed ID", async () => {
    const h = await mount({ openBreak: move });
    expect(h.root.querySelector(".widget-msg")?.textContent).toBe("Sway, eyes far off.");
    const button = h.button("primary-action");
    expect(button.textContent).toBe("Done");
    button.click();
    button.click();
    await vi.advanceTimersByTimeAsync(0);
    expect(h.answer.mock.calls).toEqual([[move.id, "done"]]);
    expect(h.root.textContent).not.toContain("Sway, eyes far off.");
  });

  it("snoozes the displayed break and ignores a stale ID or a disabled snooze", async () => {
    const h = await mount();
    const stale = h.button("break-snooze");
    expect(stale.getAttribute("aria-label")).toContain("10");
    h.push({ ...h.initial, openBreak: { ...move, canSnooze: false } });
    stale.click();
    expect(h.button("break-snooze")).toBeNull();
    await h.controller.answerBreak(move.id, "snoozed");
    expect(h.answer).not.toHaveBeenCalled();
    h.push({ ...h.initial, openBreak: move });
    h.button("break-snooze").click();
    expect(h.answer).toHaveBeenCalledExactlyOnceWith(move.id, "snoozed");
  });

  it("keeps the original eye countdown deadline across snapshot renders", async () => {
    const h = await mount();
    expect(h.button("primary-action").textContent).toBe("20 s");
    h.button("primary-action").click();
    await vi.advanceTimersByTimeAsync(7_000);
    h.push({ ...h.initial, nextMs: 1234 });
    expect(h.button("primary-action").textContent).toBe("13 s");
    const live = document.getElementById("live")!;
    expect(live.textContent).toContain("started");
    await vi.advanceTimersByTimeAsync(13_100);
    expect(h.answer).toHaveBeenCalledExactlyOnceWith(eyes.id, "done");
    expect(live.textContent).toContain("finished");
  });

  it.each([move, null])("stops quietly if the eye break is replaced or removed (%s)", async (openBreak) => {
    const h = await mount();
    h.button("primary-action").click();
    await vi.advanceTimersByTimeAsync(8_000);
    h.push({ ...h.initial, openBreak });
    await vi.advanceTimersByTimeAsync(20_000);
    expect(h.answer).not.toHaveBeenCalled();
    expect(document.getElementById("live")?.textContent).not.toContain("finished");
    expect(h.root.querySelector('[role="alert"]')).toBeNull();
  });

  it("can finish the eye countdown early", async () => {
    const h = await mount();
    h.button("primary-action").click();
    await vi.advanceTimersByTimeAsync(2000);
    h.button("primary-action").click();
    await vi.advanceTimersByTimeAsync(20_000);
    expect(h.answer).toHaveBeenCalledExactlyOnceWith(eyes.id, "done");
  });

  it("gives an open water notice priority but shows a break over quiet water", async () => {
    const h = await mount({ mode: "active", goalMl: 2000, openNoticeId: "water", waterDueNow: true });
    expect(h.button("primary-action").textContent).toContain("400");
    h.push({ ...h.initial, openNoticeId: null, openBreak: move });
    expect(h.button("primary-action").textContent).toBe("Done");
    expect(h.root.textContent).not.toContain("Water due");
    h.push({ ...h.initial, openNoticeId: null, openBreak: null });
    expect(h.root.textContent).toContain("Water due");
  });

  it("keeps a custom quick amount reachable from More while a break is displayed", async () => {
    const h = await mount({ mode: "active", hold: "goalMet", openBreak: move });
    expect(h.button("primary-action").textContent).toBe("Done");
    h.button("more").click();
    expect(h.root.querySelector('.volume-grid [data-focus-key="vol-400"]')?.textContent).toBe("400 ml");
  });
});
