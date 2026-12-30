import { call, on, type Unlisten } from "./api";
import type { ErrorCode, Locale, Snapshot } from "./contract";
import { toErrorCode } from "./i18n";

export interface StoreDeps {
  getSnapshot: () => Promise<Snapshot>;
  subscribe: (handler: (snapshot: Snapshot) => void) => Promise<Unlisten>;
  subscribeFault?: (handler: (code: ErrorCode) => void) => Promise<Unlisten>;
  extraSubscriptions?: (() => Promise<Unlisten>)[];
}

const defaultDeps: StoreDeps = {
  getSnapshot: () => call("get_snapshot"),
  subscribe: (handler) => on("wavy://changed", handler),
  subscribeFault: (handler) => on("wavy://fault", handler),
};

export function browserLocale(): Locale {
  const lang = typeof navigator !== "undefined" ? navigator.language : "en";
  return lang.toLowerCase().startsWith("pt") ? "pt-BR" : "en";
}

export interface StartupHooks {
  onBeforeStart?: () => void;
  onReady?: () => void | Promise<void>;
  onError: (locale: Locale, code: ErrorCode, retry: () => void) => void;
}

/** Shared startup runner with overlapping-retry deduplication and rollback on failure. */
export function createStartup(store: SnapshotStore, hooks: StartupHooks): () => Promise<void> {
  let inFlight: Promise<void> | null = null;
  const run = async (): Promise<void> => {
    hooks.onBeforeStart?.();
    try {
      await store.start();
      await hooks.onReady?.();
    } catch (err) {
      store.stop();
      hooks.onError(browserLocale(), toErrorCode(err), () => void start());
    }
  };
  const start = (): Promise<void> => {
    if (!inFlight) {
      inFlight = run().finally(() => {
        inFlight = null;
      });
    }
    return inFlight;
  };
  return start;
}

/**
 * Keeps the latest authoritative Snapshot while rejecting out-of-order fetch results.
 * Subscribes to `wavy://changed` before fetching, rolls back partial subscriptions on
 * failure, and refetches on window focus.
 */
export class SnapshotStore {
  private current: Snapshot | null = null;
  private eventGen = 0;
  private fetchSeq = 0;
  private listeners = new Set<(snapshot: Snapshot) => void>();
  private faultListeners = new Set<(code: ErrorCode) => void>();
  private refreshErrorListeners = new Set<(code: ErrorCode) => void>();
  private unsubs: Unlisten[] = [];
  private subscribed = false;
  private starting: Promise<void> | null = null;
  private startToken = 0;
  private readonly deps: StoreDeps;
  private readonly onFocus = (): void => {
    void this.refresh().catch((err) => {
      const code = toErrorCode(err);
      for (const listener of this.refreshErrorListeners) listener(code);
    });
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

  onRefreshError(listener: (code: ErrorCode) => void): () => void {
    this.refreshErrorListeners.add(listener);
    return () => {
      this.refreshErrorListeners.delete(listener);
    };
  }

  start(): Promise<void> {
    if (this.subscribed) return this.refresh().then(() => undefined);
    if (this.starting) return this.starting;

    const token = ++this.startToken;
    const run = async (): Promise<void> => {
      const localUnsubs: Unlisten[] = [];
      let focusAttached = false;
      const rollback = (): void => {
        if (focusAttached && typeof window !== "undefined") {
          window.removeEventListener("focus", this.onFocus);
          focusAttached = false;
        }
        while (localUnsubs.length > 0) {
          localUnsubs.pop()?.();
        }
      };

      const registers: (() => Promise<Unlisten>)[] = [
        () =>
          this.deps.subscribe((next) => {
            this.eventGen += 1;
            this.fetchSeq += 1;
            this.commit(next);
          }),
      ];
      if (this.deps.subscribeFault) {
        const subFault = this.deps.subscribeFault;
        registers.push(() =>
          subFault((code) => {
            for (const listener of this.faultListeners) listener(code);
          }),
        );
      }
      if (this.deps.extraSubscriptions) {
        registers.push(...this.deps.extraSubscriptions);
      }

      try {
        // Subscribe first so no commit between subscribe and get_snapshot is missed.
        for (const register of registers) {
          const un = await register();
          if (token !== this.startToken) {
            un();
            throw new Error("cancelled");
          }
          localUnsubs.push(un);
        }
        if (typeof window !== "undefined") {
          window.addEventListener("focus", this.onFocus);
          focusAttached = true;
        }
        this.unsubs = localUnsubs;
        this.subscribed = true;
        await this.refresh();
        if (token !== this.startToken) {
          this.stop();
        }
      } catch (err) {
        if (this.unsubs === localUnsubs) {
          this.unsubs = [];
          this.subscribed = false;
        }
        rollback();
        throw err;
      }
    };

    this.starting = run().finally(() => {
      this.starting = null;
    });
    return this.starting;
  }

  stop(): void {
    this.startToken += 1;
    if (!this.subscribed) return;
    this.subscribed = false;
    while (this.unsubs.length > 0) {
      this.unsubs.pop()?.();
    }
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
    // Read by the stylesheet where the webview cannot be told the appearance: see base.css.
    if (typeof document !== "undefined") document.documentElement.dataset.theme = next.theme;
    for (const listener of this.listeners) listener(next);
  }
}
