import type {
  BreakResponse,
  ErrorCode,
  Kind,
  NewEntry,
  Panel,
  PauseFor,
  Snapshot,
} from "../shared/contract";
import { toErrorCode } from "../shared/i18n";
import type { SnapshotStore } from "../shared/store";

export type DrawerMode = "closed" | "menu" | "custom" | "pause";

export interface WidgetDeps {
  addEntry: (entry: NewEntry) => Promise<Snapshot>;
  deleteEntry: (id: string) => Promise<Snapshot>;
  answerBreak: (id: string, response: BreakResponse) => Promise<Snapshot>;
  snooze: (noticeId: string | null) => Promise<Snapshot>;
  pause: (duration: PauseFor) => Promise<Snapshot>;
  openPanel: (panel: Panel) => Promise<null>;
  startDragging?: () => Promise<unknown>;
  closeWindow: () => Promise<null>;
  makeId?: () => string;
  undoMs?: number;
}

export interface WidgetUiState {
  drawer: DrawerMode;
  customKind: Kind;
  pending: boolean;
  justLogged: { id: string; ml: number } | null;
  failedEntry: NewEntry | null;
  errorCode: ErrorCode | null;
  errorSeq: number;
  statusNotice: string | null;
}

const DEFAULT_UNDO_MS = 10_000;

function defaultMakeId(): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return crypto.randomUUID();
  }
  return `w-${Date.now()}-${Math.random().toString(16).slice(2, 10)}`;
}

/** Pure preset list excluding the quick volume (falls back to 5 values if quick is custom). */
export function secondaryVolumes(quickMl: number): number[] {
  const all = [150, 250, 350, 500, 750, 1000];
  const filtered = all.filter((v) => v !== quickMl);
  return filtered.length === 5 ? filtered : [150, 350, 500, 750, 1000];
}

export class WidgetController {
  private readonly store: SnapshotStore;
  private readonly deps: WidgetDeps;
  private readonly makeId: () => string;
  private readonly undoMs: number;
  private readonly listeners = new Set<() => void>();
  private undoTimer: ReturnType<typeof setTimeout> | null = null;
  private inFlight = false;

  readonly ui: WidgetUiState = {
    drawer: "closed",
    customKind: "water",
    pending: false,
    justLogged: null,
    failedEntry: null,
    errorCode: null,
    errorSeq: 0,
    statusNotice: null,
  };

  constructor(store: SnapshotStore, deps: WidgetDeps) {
    this.store = store;
    this.deps = deps;
    this.makeId = deps.makeId ?? defaultMakeId;
    this.undoMs = deps.undoMs ?? DEFAULT_UNDO_MS;
  }

  subscribe(fn: () => void): () => void {
    this.listeners.add(fn);
    return () => {
      this.listeners.delete(fn);
    };
  }

  private emit(): void {
    for (const fn of this.listeners) fn();
  }

  private recordError(code: ErrorCode): void {
    if (code === "cancelled") return;
    this.ui.errorCode = code;
    this.ui.errorSeq += 1;
  }

  reportFault(code: ErrorCode): void {
    if (code === "cancelled") return;
    this.recordError(code);
    this.emit();
  }

  private clearUndoTimer(): void {
    if (this.undoTimer !== null) {
      clearTimeout(this.undoTimer);
      this.undoTimer = null;
    }
  }

  dispose(): void {
    this.clearUndoTimer();
    this.listeners.clear();
  }

  setDrawer(mode: DrawerMode): void {
    this.ui.drawer = mode;
    this.ui.errorCode = null;
    this.emit();
  }

  toggleMenu(): void {
    this.setDrawer(this.ui.drawer === "closed" ? "menu" : "closed");
  }

  setCustomKind(kind: Kind): void {
    this.ui.customKind = kind;
    this.emit();
  }

  async log(kind: Kind, ml: number, label: string | null = null): Promise<boolean> {
    if (this.inFlight) return false;
    const entry: NewEntry = {
      id: this.makeId(),
      kind,
      ml,
      label,
      occurredMs: null,
    };
    return this.submitEntry(entry);
  }

  async retry(): Promise<boolean> {
    if (this.inFlight || !this.ui.failedEntry) return false;
    return this.submitEntry(this.ui.failedEntry);
  }

  private async submitEntry(entry: NewEntry): Promise<boolean> {
    this.inFlight = true;
    this.ui.pending = true;
    this.ui.errorCode = null;
    this.emit();

    const startGen = this.store.generation;
    try {
      const snap = await this.deps.addEntry(entry);
      this.store.applyMutationResult(snap, startGen);
      this.ui.failedEntry = null;
      this.ui.drawer = "closed";
      this.clearUndoTimer();
      this.ui.justLogged = { id: entry.id, ml: entry.ml };
      this.undoTimer = setTimeout(() => {
        this.undoTimer = null;
        this.ui.justLogged = null;
        this.emit();
      }, this.undoMs);
      this.ui.statusNotice = null;
      return true;
    } catch (err) {
      this.ui.failedEntry = entry;
      this.recordError(toErrorCode(err));
      this.clearUndoTimer();
      this.ui.justLogged = null;
      return false;
    } finally {
      this.inFlight = false;
      this.ui.pending = false;
      this.emit();
    }
  }

  async undo(): Promise<boolean> {
    if (this.inFlight || !this.ui.justLogged) return false;
    const targetId = this.ui.justLogged.id;
    this.inFlight = true;
    this.ui.pending = true;
    this.emit();

    const startGen = this.store.generation;
    try {
      const snap = await this.deps.deleteEntry(targetId);
      this.store.applyMutationResult(snap, startGen);
      this.clearUndoTimer();
      this.ui.justLogged = null;
      this.ui.errorCode = null;
      this.ui.statusNotice = "undone";
      return true;
    } catch (err) {
      this.recordError(toErrorCode(err));
      return false;
    } finally {
      this.inFlight = false;
      this.ui.pending = false;
      this.emit();
    }
  }

  async answerBreak(id: string, response: BreakResponse): Promise<void> {
    const current = this.store.snapshot?.openBreak;
    if (this.inFlight || current?.id !== id || (response === "snoozed" && !current.canSnooze)) return;
    this.inFlight = true;
    this.ui.pending = true;
    this.emit();
    const startGen = this.store.generation;
    try {
      const snap = await this.deps.answerBreak(id, response);
      this.store.applyMutationResult(snap, startGen);
      this.ui.errorCode = null;
    } catch (err) {
      if (this.store.snapshot?.openBreak?.id === id) this.recordError(toErrorCode(err));
    } finally {
      this.inFlight = false;
      this.ui.pending = false;
      this.emit();
    }
  }

  async snooze(): Promise<void> {
    if (this.inFlight) return;
    const openNoticeId = this.store.snapshot?.openNoticeId ?? null;
    this.inFlight = true;
    this.ui.pending = true;
    this.emit();

    const startGen = this.store.generation;
    try {
      const snap = await this.deps.snooze(openNoticeId);
      this.store.applyMutationResult(snap, startGen);
      this.ui.drawer = "closed";
      this.ui.errorCode = null;
      this.ui.statusNotice = "snoozed";
    } catch (err) {
      this.recordError(toErrorCode(err));
    } finally {
      this.inFlight = false;
      this.ui.pending = false;
      this.emit();
    }
  }

  async pause(duration: PauseFor): Promise<void> {
    if (this.inFlight) return;
    this.inFlight = true;
    this.ui.pending = true;
    this.emit();

    const startGen = this.store.generation;
    try {
      const snap = await this.deps.pause(duration);
      this.store.applyMutationResult(snap, startGen);
      this.ui.drawer = "closed";
      this.ui.errorCode = null;
      this.ui.statusNotice = duration === "off" ? "resumed" : "paused";
    } catch (err) {
      this.recordError(toErrorCode(err));
    } finally {
      this.inFlight = false;
      this.ui.pending = false;
      this.emit();
    }
  }

  async openPanel(panel: Panel): Promise<void> {
    this.ui.drawer = "closed";
    this.emit();
    await this.deps.openPanel(panel);
  }

  async startDragging(): Promise<void> {
    await this.deps.startDragging?.();
  }

  /** Esc closes custom/pause form → expanded menu → compact → close_window. */
  async handleEscape(): Promise<void> {
    if (this.ui.drawer === "custom" || this.ui.drawer === "pause") {
      this.setDrawer("menu");
      return;
    }
    if (this.ui.drawer === "menu") {
      this.setDrawer("closed");
      return;
    }
    await this.deps.closeWindow();
  }
}
