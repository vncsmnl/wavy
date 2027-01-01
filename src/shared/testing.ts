// Helpers for the tests only. Nothing in the app may import this file.
import type { FullSettings, Snapshot } from "./contract";
import { preferences, snapshot } from "./fixtures";
import { SnapshotStore } from "./store";

/** A quiet afternoon: a goal, one litre logged and the next reminder at 18:00. */
export function makeSnapshot(overrides: Partial<Snapshot> = {}): Snapshot {
  return {
    ...snapshot,
    pureMl: 1000,
    otherMl: 0,
    goalMl: 2000,
    hold: null,
    nextMs: new Date(2026, 11, 30, 18, 0, 0, 0).getTime(),
    paused: null,
    ignored: 0,
    messageId: "widget.normal.1",
    intervalMin: 120,
    ...overrides,
  };
}

/** Before the person sets a goal. */
export function makeNoGoalSnapshot(overrides: Partial<Snapshot> = {}): Snapshot {
  return makeSnapshot({
    pureMl: 0,
    goalMl: null,
    mode: "noGoal",
    nextMs: null,
    messageId: "widget.noGoal.1",
    ...overrides,
  });
}

/** The settings of a new install: no answers and no goal. */
export function makeSettings(overrides: Partial<FullSettings> = {}): FullSettings {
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
    // A copy, so a test that edits it does not change the next one.
    preferences: { ...structuredClone(preferences), language: "en" },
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

/** A store that reads `initial`, and `push` to send it a change as the engine does. */
export function makeStore(initial: Snapshot) {
  let listener: ((snap: Snapshot) => void) | null = null;
  const store = new SnapshotStore({
    getSnapshot: async () => initial,
    subscribe: async (h) => {
      listener = h;
      return () => {};
    },
  });
  return { store, push: (snap: Snapshot) => listener?.(snap) };
}

/** Lets promises that are already settled run their callbacks. */
export async function flush(): Promise<void> {
  for (let i = 0; i < 12; i += 1) {
    await Promise.resolve();
  }
}

export function deferred<T>() {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}
