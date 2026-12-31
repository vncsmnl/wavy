import { describe, expect, it, vi } from "vitest";
import type { Snapshot } from "./contract";
import { SnapshotStore } from "./store";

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

function deferred<T>() {
  let resolve!: (v: T) => void;
  const promise = new Promise<T>((res) => {
    resolve = res;
  });
  return { promise, resolve };
}

describe("SnapshotStore", () => {
  it("subscribes before calling get_snapshot and refetches on window focus", async () => {
    const order: string[] = [];
    const store = new SnapshotStore({
      subscribe: async () => {
        order.push("subscribe");
        return () => {};
      },
      getSnapshot: async () => {
        order.push("get_snapshot");
        return makeSnap(500);
      },
    });

    await store.start();
    expect(order).toEqual(["subscribe", "get_snapshot"]);
    expect(store.snapshot?.pureMl).toBe(500);

    window.dispatchEvent(new Event("focus"));
    await Promise.resolve();
    expect(order).toEqual(["subscribe", "get_snapshot", "get_snapshot"]);
    store.stop();
  });

  it("discards stale get_snapshot when wavy://changed arrives while fetching", async () => {
    let pushEvent!: (snap: Snapshot) => void;
    const pendingFetch = deferred<Snapshot>();

    const store = new SnapshotStore({
      subscribe: async (handler) => {
        pushEvent = handler;
        return () => {};
      },
      getSnapshot: () => pendingFetch.promise,
    });

    const startPromise = store.start();
    await Promise.resolve();
    pushEvent(makeSnap(1250));
    pendingFetch.resolve(makeSnap(500));
    await startPromise;

    expect(store.snapshot?.pureMl).toBe(1250);
    store.stop();
  });

  it("discards out-of-order refresh and stale mutation return", async () => {
    let pushEvent!: (snap: Snapshot) => void;
    const first = deferred<Snapshot>();
    const second = deferred<Snapshot>();
    const getSnapshot = vi
      .fn<() => Promise<Snapshot>>()
      .mockReturnValueOnce(Promise.resolve(makeSnap(100)))
      .mockReturnValueOnce(first.promise)
      .mockReturnValueOnce(second.promise);

    const store = new SnapshotStore({
      subscribe: async (handler) => {
        pushEvent = handler;
        return () => {};
      },
      getSnapshot,
    });

    await store.start();
    const p1 = store.refresh();
    const p2 = store.refresh();
    second.resolve(makeSnap(750));
    await p2;
    first.resolve(makeSnap(250));
    await p1;
    expect(store.snapshot?.pureMl).toBe(750);

    const startGen = store.generation;
    pushEvent(makeSnap(1000));
    const applied = store.applyMutationResult(makeSnap(900), startGen);
    expect(applied).toBe(false);
    expect(store.snapshot?.pureMl).toBe(1000);
    store.stop();
  });

  it("Finding 4: rolls back partial subscriptions, deduplicates overlapping starts, and leaks zero listeners", async () => {
    let activeListeners = 0;
    let subCalls = 0;
    let faultCalls = 0;
    const firstSub = deferred<() => void>();

    const store = new SnapshotStore({
      subscribe: async () => {
        subCalls += 1;
        if (subCalls === 1) {
          const un = await firstSub.promise;
          return un;
        }
        activeListeners += 1;
        let released = false;
        return () => {
          if (!released) {
            released = true;
            activeListeners -= 1;
          }
        };
      },
      subscribeFault: async () => {
        faultCalls += 1;
        if (faultCalls === 1) {
          throw new Error("fault subscribe failed");
        }
        activeListeners += 1;
        let released = false;
        return () => {
          if (!released) {
            released = true;
            activeListeners -= 1;
          }
        };
      },
      getSnapshot: async () => makeSnap(250),
    });

    // Overlapping start() calls share the single in-flight subscription attempt.
    const attempt1 = store.start();
    const attempt2 = store.start();
    await Promise.resolve();
    expect(subCalls).toBe(1);

    activeListeners += 1;
    let releasedFirst = false;
    firstSub.resolve(() => {
      if (!releasedFirst) {
        releasedFirst = true;
        activeListeners -= 1;
      }
    });

    await expect(attempt1).rejects.toThrow("fault subscribe failed");
    await expect(attempt2).rejects.toThrow("fault subscribe failed");
    expect(activeListeners).toBe(0);

    // Retry succeeds and stop() cleans up every registered listener.
    await store.start();
    expect(activeListeners).toBe(2);
    store.stop();
    expect(activeListeners).toBe(0);
  });
});
