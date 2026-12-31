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
  const pause = vi.fn(async () => ({ ...initial, hold: null, paused: null }));
  const controller = new WidgetController(store, {
    addEntry: vi.fn(),
    deleteEntry: vi.fn(),
    answerBreak: answer,
    snooze: vi.fn(),
    pause,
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
  return { root: view.root, answer, pause, button, push, initial, controller };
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

  it.each(["noGoal", "passive"] as const)(
    "supports pausing and resuming breaks in %s mode, also with the drawer open",
    async (mode) => {
      const untilMs = new Date(2026, 11, 30, 15, 30, 0, 0).getTime();
      const h = await mount({
        mode,
        goalMl: null,
        hold: null,
        paused: null,
        nextMs: null,
        openNoticeId: null,
        nextBreak: null,
        openBreak: null,
      });

      // With no breaks and no pause, both Snooze and Pause are disabled.
      h.button("more").click();
      expect(h.button("snooze").disabled).toBe(true);
      expect(h.button("open-pause").disabled).toBe(true);

      // With a scheduled nextBreak, Pause is enabled and opens the pause drawer; Snooze stays disabled.
      h.push({ ...h.initial, nextBreak: { kind: "eyes", atMs: untilMs } });
      expect(h.button("snooze").disabled).toBe(true);
      expect(h.button("open-pause").disabled).toBe(false);
      expect(h.button("open-pause").textContent).toBe("Pause");

      // With an openBreak (and no nextBreak), Pause is also enabled.
      h.push({ ...h.initial, nextBreak: null, openBreak: move });
      expect(h.button("snooze").disabled).toBe(true);
      expect(h.button("open-pause").disabled).toBe(false);
      h.button("open-pause").click();
      expect(h.root.querySelector('[data-focus-key="pause-1h"]')).not.toBeNull();

      // A pause made in Settings shows Paused badge, message, and Resume while drawer is closed and open.
      h.controller.setDrawer("closed");
      h.push({ ...h.initial, hold: "paused", paused: { untilMs } });
      expect(h.root.querySelector(".widget-status")?.textContent).toContain("Paused");
      expect(h.root.querySelector(".widget-msg")?.textContent).toBe("Quiet until 15:30.");
      expect(h.button("primary-action").textContent).toContain("Resume");

      h.button("more").click();
      expect(h.root.querySelector(".widget-status")?.textContent).toContain("Paused");
      expect(h.root.querySelector(".widget-msg")?.textContent).toBe("Quiet until 15:30.");
      expect(h.button("primary-action").textContent).toContain("Resume");
      expect(h.button("snooze").disabled).toBe(true);
      expect(h.button("open-pause").disabled).toBe(false);
      expect(h.button("open-pause").textContent).toBe("Resume");

      // Indefinite pause shows the forever message; Resume tool calls pause("off").
      h.push({ ...h.initial, hold: "paused", paused: { untilMs: null } });
      expect(h.root.querySelector(".widget-msg")?.textContent).toBe("Quiet until you resume.");
      h.button("open-pause").click();
      await vi.advanceTimersByTimeAsync(0);
      expect(h.pause).toHaveBeenCalledWith("off");

      // Even if hold is null while paused is non-null (breaks turned off), drawer tool says Resume.
      h.pause.mockClear();
      h.controller.setDrawer("menu");
      h.push({ ...h.initial, hold: null, paused: { untilMs: null } });
      expect(h.button("open-pause").disabled).toBe(false);
      expect(h.button("open-pause").textContent).toBe("Resume");
    },
  );

  it("gates water Snooze on nextMs or openNoticeId and shows Resume in drawer when paused under goalMet", async () => {
    const h = await mount({
      mode: "active",
      goalMl: 2000,
      hold: null,
      paused: null,
      nextMs: null,
      openNoticeId: null,
      openBreak: null,
    });
    h.button("more").click();
    expect(h.button("snooze").disabled).toBe(true);
    expect(h.button("open-pause").disabled).toBe(false);

    h.push({ ...h.initial, nextMs: new Date(2026, 11, 30, 18, 0).getTime() });
    expect(h.button("snooze").disabled).toBe(false);

    h.push({ ...h.initial, nextMs: null, openNoticeId: "n-1" });
    expect(h.button("snooze").disabled).toBe(false);

    h.push({ ...h.initial, hold: "goalMet", paused: { untilMs: null }, nextMs: null, openNoticeId: null });
    expect(h.button("open-pause").disabled).toBe(false);
    expect(h.button("open-pause").textContent).toBe("Resume");
  });

  it("shows no clock and makes no reminder promise in active mode when nextMs is null", async () => {
    const h = await mount({
      mode: "active",
      goalMl: 2000,
      hold: null,
      paused: null,
      nextMs: null,
      openNoticeId: null,
      openBreak: null,
      waterDueNow: false,
    });
    expect(h.root.querySelector(".widget-status")).toBeNull();

    h.push({ ...h.initial, hold: "asleep" });
    expect(h.root.querySelector(".widget-status")).toBeNull();

    h.push({ ...h.initial, hold: "goalMet", pureMl: 2000 });
    const status = h.root.querySelector(".widget-status")!;
    expect(status.querySelector(".sr-only")?.textContent).toBe("Goal met");
    expect(status.textContent).not.toContain("reminder");

    h.push({ ...h.initial, hold: "goalMet", pureMl: 2000, locale: "pt-BR" });
    const ptStatus = h.root.querySelector(".widget-status")!;
    expect(ptStatus.querySelector(".sr-only")?.textContent).toBe("Meta atingida");
    expect(ptStatus.textContent).not.toContain("lembrete");

    h.push({ ...h.initial, hold: "goalMet", pureMl: 2000, nextMs: new Date(2026, 11, 31, 8, 0).getTime() });
    expect(h.root.querySelector(".widget-status .sr-only")?.textContent).toBe("Goal met. Next reminder tomorrow");
  });

  describe("tone at the end of the eye countdown", () => {
    const starts = vi.fn();
    const close = vi.fn(async () => {});
    let created = 0;
    let state = "running";
    let resume = async () => {};

    class FakeAudio {
      currentTime = 0;
      destination = {};
      state = state;
      resume = resume;
      close = close;
      constructor() { created += 1; }
      createGain() {
        const gain = { setValueAtTime() {}, linearRampToValueAtTime() {}, exponentialRampToValueAtTime() {} };
        return { gain, connect() {} };
      }
      createOscillator() {
        return { frequency: { value: 0 }, connect() {}, start: starts, stop() {}, onended: null };
      }
    }

    beforeEach(() => {
      starts.mockClear();
      close.mockClear();
      created = 0;
      state = "running";
      resume = async () => {};
      vi.stubGlobal("AudioContext", FakeAudio);
    });

    afterEach(() => vi.unstubAllGlobals());

    it("sounds once, and the answer does not cut it", async () => {
      const h = await mount({ breakSound: true });
      h.button("primary-action").click();
      await vi.advanceTimersByTimeAsync(19_000);
      expect(starts).not.toHaveBeenCalled();
      await vi.advanceTimersByTimeAsync(10_000);
      expect(starts).toHaveBeenCalledOnce();
      expect(close).not.toHaveBeenCalled();
      expect(h.answer).toHaveBeenCalledExactlyOnceWith(eyes.id, "done");
    });

    it("needs break sound", async () => {
      const h = await mount();
      h.button("primary-action").click();
      await vi.advanceTimersByTimeAsync(21_000);
      expect(h.answer).toHaveBeenCalledOnce();
      expect(created).toBe(0);
    });

    it("follows break sound turned off during the countdown", async () => {
      const h = await mount({ breakSound: true });
      h.button("primary-action").click();
      h.push({ ...h.initial, breakSound: false });
      await vi.advanceTimersByTimeAsync(21_000);
      expect(starts).not.toHaveBeenCalled();
      expect(close).toHaveBeenCalledOnce();
    });

    it.each(["primary-action", "break-snooze", "replaced", "removed"])("stays silent when cut short by %s", async (how) => {
      const h = await mount({ breakSound: true });
      h.button("primary-action").click();
      await vi.advanceTimersByTimeAsync(5_000);
      if (how === "replaced") h.push({ ...h.initial, openBreak: move });
      else if (how === "removed") h.push({ ...h.initial, openBreak: null });
      else h.button(how).click();
      await vi.advanceTimersByTimeAsync(21_000);
      expect(starts).not.toHaveBeenCalled();
      expect(close).toHaveBeenCalledOnce();
    });

    it.each(["missing", "suspended", "refused"])("still finishes the break when audio is %s", async (failure) => {
      if (failure === "missing") vi.stubGlobal("AudioContext", undefined);
      else state = "suspended";
      if (failure === "refused") resume = async () => { throw new Error("refused"); };
      const h = await mount({ breakSound: true });
      h.button("primary-action").click();
      await vi.advanceTimersByTimeAsync(21_000);
      expect(starts).not.toHaveBeenCalled();
      expect(h.answer).toHaveBeenCalledExactlyOnceWith(eyes.id, "done");
      expect(h.root.querySelector('[role="alert"]')).toBeNull();
    });
  });
});
