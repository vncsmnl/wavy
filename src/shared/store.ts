import { call, on, type Unlisten } from "./api";
import type { ErrorCode, Snapshot } from "./contract";

export interface StoreDeps {
  getSnapshot: () => Promise<Snapshot>;
  subscribe: (handler: (snapshot: Snapshot) => void) => Promise<Unlisten>;
  subscribeFault?: (handler: (code: ErrorCode) => void) => Promise<Unlisten>;
}

const defaultDeps: StoreDeps = {
  getSnapshot: () => call("get_snapshot"),
  subscribe: (handler) => on("wavy://changed", handler),
  subscribeFault: (handler) => on("wavy://fault", handler),
};

/**
 * Keeps the latest authoritative Snapshot while rejecting out-of-order fetch results.
 * Subscribes to `wavy://changed` before fetching, and refetches on window focus.
 */
export class SnapshotStore {
  private current: Snapshot | null = null;
  private eventGen = 0;
  private fetchSeq = 0;
  private listeners = new Set<(snapshot: Snapshot) => void>();
  private faultListeners = new Set<(code: ErrorCode) => void>();
  private unlistenChanged: Unlisten | null = null;
  private unlistenFault: Unlisten | null = null;
  private started = false;
  private readonly deps: StoreDeps;
  private readonly onFocus = (): void => {
    void this.refresh();
  };

  constructor(deps: StoreDeps = defaultDeps) {
    this.deps = deps;
  }

  get snapshot(): Snapshot | null {
    return this.current;
  }

  /** Capture before a mutation so stale mutation returns cannot overwrite newer events. */
  get generation(): number {
    return this.eventGen;
  }

  subscribe(listener: (snapshot: Snapshot) => void): () => void {
    this.listeners.add(listener);
    if (this.current) listener(this.current);
    return () => {
      this.listeners.delete(listener);
    };
  }

  onFault(listener: (code: ErrorCode) => void): () => void {
    this.faultListeners.add(listener);
    return () => {
      this.faultListeners.delete(listener);
    };
  }

  async start(): Promise<void> {
    if (this.started) return;
    this.started = true;

    // Subscribe first so no commit between subscribe and get_snapshot is missed.
    this.unlistenChanged = await this.deps.subscribe((next) => {
      this.eventGen += 1;
      this.fetchSeq += 1;
      this.commit(next);
    });

    if (this.deps.subscribeFault) {
      this.unlistenFault = await this.deps.subscribeFault((code) => {
        for (const listener of this.faultListeners) listener(code);
      });
    }

    if (typeof window !== "undefined") {
      window.addEventListener("focus", this.onFocus);
    }

    await this.refresh();
  }

  stop(): void {
    if (!this.started) return;
    this.started = false;
    this.unlistenChanged?.();
    this.unlistenFault?.();
    this.unlistenChanged = null;
    this.unlistenFault = null;
    if (typeof window !== "undefined") {
      window.removeEventListener("focus", this.onFocus);
    }
  }

  async refresh(): Promise<Snapshot | null> {
    const startGen = this.eventGen;
    const seq = ++this.fetchSeq;
    const next = await this.deps.getSnapshot();
    if (this.eventGen !== startGen || this.fetchSeq !== seq) {
      return this.current;
    }
    this.commit(next);
    return next;
  }

  applyMutationResult(next: Snapshot, startedAtGeneration: number): boolean {
    if (this.eventGen !== startedAtGeneration) return false;
    this.fetchSeq += 1;
    this.commit(next);
    return true;
  }

  private commit(next: Snapshot): void {
    this.current = next;
    for (const listener of this.listeners) listener(next);
  }
}
