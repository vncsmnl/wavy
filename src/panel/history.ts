import { call } from "../shared/api";
import type {
  Day,
  Entry,
  ErrorCode,
  History,
  Kind,
  Locale,
  Notice,
  Snapshot,
} from "../shared/contract";
import {
  addDays,
  announce,
  append,
  buildMonthGrid,
  captureFocus,
  clear,
  combineDayAndTime,
  createSegmented,
  el,
  extractLocalTimeInput,
  localDayOf,
  monthRange,
  parseDay,
  shiftMonth,
} from "../shared/dom";
import {
  createActionRow,
  createTimeInput,
  createUnitField,
  createErrorBanner,
  renderErrorShell,
  restoreViewFocus,
} from "../shared/fields";
import { createIcon } from "../shared/icons";
import {
  errorText,
  formatEntryDayLabel,
  formatMonthTitle,
  formatNumber,
  formatTime,
  formatWeekdayNarrow,
  formatWeekdayShortHeaders,
  msg,
  parseTimeInput,
  plural,
  readTyped,
  t,
  toErrorCode,
} from "../shared/i18n";
import type { SnapshotStore } from "../shared/store";
import { renderSegmentSelection } from "./segment-arrival";

type HistoryTab = "week" | "month" | "notices";

// The engine accepts a rolling window, including part of the oldest local day.
const MAX_AGE_MS = 366 * 24 * 60 * 60 * 1000;
const NOW_MS = 5 * 60 * 1000;

function newEntryId(): string {
  return typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
    ? crypto.randomUUID()
    : `h-${Date.now()}-${Math.random().toString(16).slice(2, 10)}`;
}

export class HistoryView {
  private readonly container: HTMLElement;
  private readonly store: SnapshotStore;
  private readonly errorBanner = createErrorBanner();
  private tab: HistoryTab = "week";
  private lastToday: Day = "2026-12-30";
  private selectedDay: Day = "2026-12-30";
  private followingTodayDay = true;
  private monthYear = 2026;
  private monthNum = 12;
  private followingTodayMonth = true;
  private weekHistory: History | null = null;
  private monthHistory: History | null = null;
  private weekReqSeq = 0;
  private monthReqSeq = 0;
  private weekError: ErrorCode | null = null;
  private monthError: ErrorCode | null = null;
  private actionError: ErrorCode | null = null;
  private editingEntry: Entry | { id: string; day: Day; occurredMs: null; nowMs: number | null } | null = null;
  private editKind: Kind = "water";
  private editMlDraft = "";
  private editLabelDraft = "";
  private editOriginalTimeDraft = "";
  private editTimeDraft = "";
  private editTimeOpen = false;
  private validationMessage: string | null = null;
  private pending = false;
  private userSwitchedTab = false;
  private initialized = false;
  private disposed = false;
  private wasEditing = false;
  private lastRangeChange = -Infinity;
  private monthMotion: { started: number; repeat: boolean } | null = null;
  private lastRenderedTab: HistoryTab | null = null;
  private lastWeekRange: string | null = null;

  constructor(container: HTMLElement, store: SnapshotStore) {
    this.container = container;
    this.store = store;
  }

  dispose(): void {
    this.disposed = true;
  }

  private isAlive(): boolean {
    return !this.disposed && this.container.isConnected;
  }

  private syncError(): void {
    const code = this.editingEntry
      ? this.actionError
      : this.tab === "month"
        ? (this.monthError ?? this.actionError)
        : (this.weekError ?? this.actionError);
    const text = this.validationMessage ?? (code ? errorText(this.locale, code) : null);
    this.errorBanner.set(text, this.validationMessage ? "validation" : code);
  }

  showExternalError(code: ErrorCode): void {
    if (!this.isAlive() || code === "cancelled") return;
    this.actionError = code;
    this.syncError();
  }

  private get locale(): Locale {
    return this.store.snapshot?.locale ?? "pt-BR";
  }

  private get today(): Day {
    return this.store.snapshot?.day ?? this.lastToday;
  }

  async mount(): Promise<void> {
    this.actionError = null;
    const snap = this.store.snapshot;
    if (snap) {
      this.lastToday = snap.day;
      this.selectedDay = snap.day;
      this.followingTodayDay = true;
      const parts = parseDay(snap.day);
      this.monthYear = parts.year;
      this.monthNum = parts.month;
      this.followingTodayMonth = true;
    }

    if (import.meta.env.DEV || import.meta.env.MODE === "mock") {
      const tabParam = new URLSearchParams(window.location.search).get("tab");
      if (tabParam === "month" || tabParam === "notices" || tabParam === "week") {
        this.tab = tabParam;
        this.userSwitchedTab = true;
      }
      await this.loadData();
      if (!this.isAlive()) return;
      if (tabParam === "edit" && this.weekHistory?.entries.length) {
        const target =
          this.weekHistory.entries.find((e) => e.day === this.today && e.kind === "water") ??
          this.weekHistory.entries[0]!;
        this.startEdit(target);
      }
    } else {
      await this.loadData();
    }
    if (!this.isAlive()) return;
    this.initialized = true;
    this.render();
  }

  onSnapshot(): void {
    if (!this.initialized || !this.isAlive()) return;
    const snap = this.store.snapshot;
    if (snap && snap.day !== this.lastToday) {
      // Advance default selection and current month across midnight; preserve explicit older choices.
      this.lastToday = snap.day;
      if (this.editingEntry?.occurredMs === null) {
        // Keep the chosen date if midnight passes while adding an entry.
        this.followingTodayDay = false;
        this.followingTodayMonth = false;
      }
      if (this.followingTodayDay) this.selectedDay = snap.day;
      if (this.followingTodayMonth) {
        const parts = parseDay(snap.day);
        this.monthYear = parts.year;
        this.monthNum = parts.month;
      }
    }
    if (!this.editingEntry) {
      void this.loadData().then(() => {
        if (this.isAlive()) this.render(false);
      });
    }
  }

  private async loadData(): Promise<void> {
    await Promise.all([this.loadWeek(), this.loadMonth()]);
  }

  private async loadWeek(): Promise<void> {
    const seq = ++this.weekReqSeq;
    const weekFrom = addDays(this.today, -6);
    try {
      const week = await call("get_history", { from: weekFrom, to: this.today });
      if (!this.isAlive() || seq !== this.weekReqSeq) return;
      this.weekHistory = week;
      this.weekError = null;
    } catch (err) {
      if (!this.isAlive() || seq !== this.weekReqSeq) return;
      this.weekError = toErrorCode(err);
    }
  }

  private async loadMonth(): Promise<void> {
    const seq = ++this.monthReqSeq;
    const { from, to } = monthRange(this.monthYear, this.monthNum);
    try {
      const month = await call("get_history", { from, to });
      if (!this.isAlive() || seq !== this.monthReqSeq) return;
      const current = monthRange(this.monthYear, this.monthNum);
      if (current.from !== from || current.to !== to) return;
      this.monthHistory = month;
      this.monthError = null;
    } catch (err) {
      if (!this.isAlive() || seq !== this.monthReqSeq) return;
      this.monthError = toErrorCode(err);
    }
  }

  private startEdit(entry?: Entry): void {
    const snap = this.store.snapshot;
    if (!snap || this.pending) return;
    const now = Date.now();
    const nowMs = this.selectedDay === localDayOf(now) ? now : null;
    this.editingEntry = entry ?? { id: newEntryId(), day: this.selectedDay, occurredMs: null, nowMs };
    this.editKind = entry?.kind ?? "water";
    this.editMlDraft = String(entry?.ml ?? snap.quickMl);
    this.editLabelDraft = entry?.label ?? "";
    const initialMs = entry?.occurredMs ?? nowMs;
    const timeStr = initialMs === null ? "12:00" : extractLocalTimeInput(initialMs);
    this.editOriginalTimeDraft = timeStr;
    this.editTimeDraft = timeStr;
    this.editTimeOpen = !entry;
    this.actionError = null;
    this.validationMessage = null;
    this.render();
  }

  private async mutateEntry(action: () => Promise<void>): Promise<void> {
    if (this.pending) return;
    this.pending = true;
    this.actionError = null;
    try {
      await action();
    } catch (err) {
      if (!this.isAlive()) return;
      this.actionError = toErrorCode(err);
    } finally {
      this.pending = false;
      if (this.isAlive()) this.render();
    }
  }

  private saveEdit(): void {
    const entry = this.editingEntry;
    if (!entry || this.pending) return;
    const ml = Math.round(Number(this.editMlDraft));
    if (!Number.isFinite(ml) || ml < 1 || ml > 5000) {
      this.validationMessage = t(this.locale, "ui.widget.invalidVolume");
      this.syncError();
      return;
    }

    // A programmatic click can skip blur.
    const field = this.container.querySelector<HTMLInputElement>("#edit-entry-time");
    if (field) this.editTimeDraft = readTyped(field.value) ?? this.editTimeDraft;
    // Keep the actual instant for an unchanged time, including the second occurrence of a repeated hour.
    let occurredMs = entry.occurredMs === null ? entry.nowMs : entry.occurredMs;
    if (occurredMs === null || this.editTimeDraft !== this.editOriginalTimeDraft) {
      const day = entry.occurredMs === null ? entry.day : localDayOf(entry.occurredMs);
      const combined = combineDayAndTime(day, this.editTimeDraft);
      const now = Date.now();
      // Date moves a skipped local time forward during a daylight saving change.
      if (
        combined === null ||
        localDayOf(combined) !== day ||
        extractLocalTimeInput(combined) !== this.editTimeDraft ||
        (entry.occurredMs === null && (combined > now || combined < now - MAX_AGE_MS))
      ) {
        this.validationMessage = t(this.locale, "ui.error.invalidInput");
        this.syncError();
        return;
      }
      occurredMs = combined;
    }

    this.validationMessage = null;
    void this.mutateEntry(async () => {
      const startGen = this.store.generation;
      const label =
        this.editKind === "other" && this.editLabelDraft.trim() ? this.editLabelDraft.trim() : null;
      const values = { id: entry.id, kind: this.editKind, ml, label, occurredMs };
      const snap = entry.occurredMs === null
        // Without a time it is logged now, which also answers an open reminder.
        // A form left open longer keeps the time it shows.
        ? await call("add_entry", { entry: occurredMs === entry.nowMs && entry.day === localDayOf(Date.now()) &&
          Date.now() - occurredMs <= NOW_MS ? { ...values, occurredMs: null } : values })
        : await call("edit_entry", { edit: values });
      if (!this.isAlive()) return;
      this.store.applyMutationResult(snap, startGen);
      this.editingEntry = null;
      announce(t(this.locale, entry.occurredMs === null ? "ui.history.added" : "ui.history.saved"));
      await this.loadData();
    });
  }

  private deleteEditing(): void {
    const entry = this.editingEntry;
    if (!entry || entry.occurredMs === null || this.pending) return;
    void this.mutateEntry(async () => {
      const startGen = this.store.generation;
      const snap = await call("delete_entry", { id: entry.id });
      if (!this.isAlive()) return;
      this.store.applyMutationResult(snap, startGen);
      this.editingEntry = null;
      announce(t(this.locale, "ui.history.deleted"));
      await this.loadData();
    });
  }

  private logQuickFromEmpty(): void {
    const snap = this.store.snapshot;
    if (!snap || this.pending) return;
    const id = newEntryId();
    void this.mutateEntry(async () => {
      const startGen = this.store.generation;
      const next = await call("add_entry", {
        entry: { id, kind: "water", ml: snap.quickMl, label: null, occurredMs: null },
      });
      if (!this.isAlive()) return;
      this.store.applyMutationResult(next, startGen);
      announce(t(this.locale, "ui.widget.loggedMl", { ml: formatNumber(this.locale, snap.quickMl) }));
      await this.loadData();
    });
  }

  private renderRangeRetry(loc: Locale, reload: () => Promise<void>): HTMLElement {
    return el("button", {
      className: "btn btn--secondary",
      text: t(loc, "ui.common.retry"),
      attrs: { type: "button" },
      on: {
        click: () => {
          void reload().then(() => {
            if (this.isAlive()) this.render();
          });
        },
      },
    });
  }

  render(animateRange = true, monthMotion?: { started: number; repeat: boolean }): void {
    if (!this.isAlive()) return;
    const snap = this.store.snapshot;
    const loc = this.locale;

    if (!this.weekHistory && !this.monthHistory && (this.weekError || this.monthError)) {
      const code = this.weekError ?? this.monthError;
      const message = (code ? errorText(loc, code) : null) ?? t(loc, "ui.error.internal");
      renderErrorShell(this.container, message, t(loc, "ui.common.retry"), () => void this.mount());
      return;
    }

    const savedFocus = captureFocus(this.container);
    // The heading has no focus key, so a redraw must hand its focus to the new one.
    const focusHeading = this.wasEditing !== Boolean(this.editingEntry) ||
      (document.activeElement?.tagName === "H1" && this.container.contains(document.activeElement));
    this.wasEditing = Boolean(this.editingEntry);

    clear(this.container);
    this.syncError();
    const shell = el("main", { className: "panel-shell" });

    if (this.editingEntry) {
      this.renderEdit(shell, loc);
      this.container.appendChild(shell);
      restoreViewFocus(this.container, shell, savedFocus, focusHeading);
      return;
    }

    const isEmpty =
      !this.userSwitchedTab &&
      this.tab === "week" &&
      this.weekHistory !== null &&
      this.weekHistory.averageMl === null &&
      this.weekHistory.entries.length === 0 &&
      this.weekHistory.notices.length === 0;

    if (isEmpty && snap) {
      append(
        shell,
        this.errorBanner.el,
        el("h1", { className: "panel-title", text: t(loc, "ui.history.title") }),
        el("div", { className: "empty-state" }, [
          el("h2", { className: "empty-state__title", text: t(loc, "ui.history.emptyTitle") }),
          el("p", { className: "empty-state__sub", text: t(loc, "ui.history.emptySub") }),
          el("button", {
            className: "btn btn--primary",
            text: t(loc, "ui.history.emptyAction", { ml: formatNumber(loc, snap.quickMl) }),
            attrs: { type: "button", disabled: this.pending || undefined },
            on: { click: () => this.logQuickFromEmpty() },
          }),
          el("button", {
            className: "btn btn--secondary",
            text: t(loc, "ui.history.chooseDay"),
            attrs: { type: "button" },
            on: {
              click: () => {
                this.userSwitchedTab = true;
                this.render();
                this.container.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]')?.focus();
              },
            },
          }),
        ]),
      );
      this.container.appendChild(shell);
      restoreViewFocus(this.container, shell, savedFocus, focusHeading);
      return;
    }

    const header = el("div", { className: "panel-header" }, [
      el("h1", { className: "panel-title", text: t(loc, "ui.history.title") }),
      createSegmented({
        ariaLabel: t(loc, "ui.history.tabsLabel"),
        focusKey: "history-tab",
        role: "tablist",
        compact: true,
        selected: this.tab,
        items: [
          { value: "week", label: t(loc, "ui.history.tabWeek") },
          { value: "month", label: t(loc, "ui.history.tabMonth") },
          { value: "notices", label: t(loc, "ui.history.tabNotices") },
        ],
        onSelect: (next) => {
          if (next !== this.tab) this.monthMotion = null;
          this.tab = next;
          this.userSwitchedTab = true;
          renderSegmentSelection(this.container, `history-tab-${next}`, () => this.render());
        },
      }),
    ]);

    const body = el("div", { className: "panel-body", attrs: { role: "tabpanel" } });
    const tabChanged = this.lastRenderedTab !== null && this.lastRenderedTab !== this.tab;
    this.lastRenderedTab = this.tab;
    const rangeChanged = tabChanged;
    const repeat = rangeChanged && performance.now() - this.lastRangeChange < 1500;
    if (rangeChanged) this.lastRangeChange = performance.now();
    if (animateRange && tabChanged) body.classList.add("history-tab-enter");
    if (animateRange && monthMotion && this.tab === "month") {
      body.classList.add("history-month-enter");
      body.classList.toggle("history-range-repeat", monthMotion.repeat);
      body.style.animationDelay = `${-Math.max(0, performance.now() - monthMotion.started)}ms`;
    } else if (repeat) {
      body.classList.add("history-range-repeat");
    }
    if (this.tab === "week") {
      this.renderWeek(body, loc, snap, animateRange, repeat);
    } else {
      this.lastWeekRange = null;
      if (this.tab === "month") this.renderMonth(body, loc, snap);
      else this.renderNotices(body, loc);
    }

    append(shell, this.errorBanner.el, header, body);
    this.container.appendChild(shell);
    restoreViewFocus(this.container, shell, savedFocus, focusHeading);
  }

  private renderWeek(body: HTMLElement, loc: Locale, snap: Snapshot | null, animateRange: boolean, repeat: boolean): void {
    const history = this.weekHistory;
    if (!history) {
      if (this.weekError) body.appendChild(this.renderRangeRetry(loc, () => this.loadWeek()));
      return;
    }

    const activeMode = snap?.mode === "active";
    const statsItems: HTMLElement[] = [];
    if (history.averageMl !== null) {
      statsItems.push(
        el("div", { className: "stat" }, [
          el("span", { className: "stat__num", text: `${formatNumber(loc, history.averageMl)} ml` }),
          el("span", { className: "stat__label", text: t(loc, "ui.history.perDay") }),
        ]),
      );
    }
    if (activeMode) {
      statsItems.push(
        el("div", { className: "stat" }, [
          el("span", { className: "stat__num", text: plural(loc, "ui.history.days", history.streak) }),
          el("span", { className: "stat__label", text: t(loc, "ui.history.onGoal") }),
        ]),
      );
    }
    if (statsItems.length > 0) {
      body.append(el("div", { className: "stats-row" }, statsItems), el("div", { className: "gap-16" }));
    }

    const maxPure = Math.max(1, ...history.days.map((d) => Math.max(d.pureMl, d.goalMl ?? 0)));
    const chart = el("div", { className: "week-chart" });
    const range = `${history.days[0]?.day}/${history.days.at(-1)?.day}`;
    const animateBars = animateRange && range !== this.lastWeekRange;
    if (animateBars) chart.classList.add("week-chart--enter");
    if (repeat) chart.classList.add("history-range-repeat");
    this.lastWeekRange = range;
    for (const dayStat of history.days) {
      const denom = activeMode && dayStat.goalMl ? dayStat.goalMl : maxPure;
      const pct = Math.min(100, Math.round((dayStat.pureMl / denom) * 100));
      const isSelected = dayStat.day === this.selectedDay;
      const dayLabel =
        dayStat.day === this.today ? t(loc, "ui.history.today") : formatWeekdayNarrow(loc, dayStat.day);
      const aria =
        activeMode && dayStat.goalMl
          ? t(loc, "ui.history.dayBarGoalAria", {
              day: formatEntryDayLabel(loc, dayStat.day, this.today),
              pure: formatNumber(loc, dayStat.pureMl),
              goal: formatNumber(loc, dayStat.goalMl),
            })
          : t(loc, "ui.history.dayBarAria", {
              day: formatEntryDayLabel(loc, dayStat.day, this.today),
              pure: formatNumber(loc, dayStat.pureMl),
            });

      const fill = el("span", {
        className: activeMode && dayStat.met ? "week-day__fill week-day__fill--met" : "week-day__fill",
      });
      fill.style.height = `${pct}%`;
      if (animateBars) {
        fill.style.setProperty("--bar-index", String(chart.childElementCount));
      }

      chart.appendChild(
        el(
          "button",
          {
            className: isSelected ? "week-day is-selected" : "week-day",
            attrs: {
              type: "button",
              "data-focus-key": `week-${dayStat.day}`,
              "aria-pressed": String(isSelected),
              "aria-label": aria,
            },
            on: {
              click: () => {
                this.selectedDay = dayStat.day;
                this.followingTodayDay = dayStat.day === this.today;
                this.render();
              },
            },
          },
          [el("span", { className: "week-day__glass" }, [fill]), el("span", { className: "week-day__label", text: dayLabel })],
        ),
      );
    }

    body.appendChild(chart);
    if (history.days.some((day) => day.day === this.selectedDay)) this.renderDay(body, history, loc);
  }

  private renderMonth(body: HTMLElement, loc: Locale, snap: Snapshot | null): void {
    const activeMode = snap?.mode === "active";
    const todayParts = parseDay(this.today);
    const history = this.monthHistory;
    const statsByDay = new Map((history?.days ?? []).map((d) => [d.day, d]));
    const metCount = (history?.days ?? []).filter((d) => d.met).length;

    const shiftTo = (delta: number): void => {
      const next = shiftMonth(this.monthYear, this.monthNum, delta);
      this.monthYear = next.year;
      this.monthNum = next.month;
      this.followingTodayMonth =
        next.year === todayParts.year && next.month === todayParts.month;
      // Clear stale month stats and error while the new range loads.
      this.monthHistory = null;
      this.monthError = null;
      const started = performance.now();
      const motion = { started, repeat: started - this.lastRangeChange < 1500 };
      this.lastRangeChange = started;
      this.monthMotion = motion;
      this.render(true, motion);
      void this.loadMonth().then(() => {
        if (this.isAlive() && this.tab === "month" && this.monthMotion === motion) {
          this.render(true, motion);
        }
      });
    };

    body.append(
      el("div", { className: "month-bar" }, [
        el("div", { className: "month-nav" }, [
          el(
            "button",
            {
              className: "month-nav__btn",
              attrs: { type: "button", "data-focus-key": "month-prev", "aria-label": t(loc, "ui.history.prevMonth") },
              on: { click: () => shiftTo(-1) },
            },
            [createIcon("chevLeft", 16, 2)],
          ),
          el("h2", {
            className: "month-title",
            text: formatMonthTitle(loc, this.monthYear, this.monthNum, todayParts.year),
          }),
          el(
            "button",
            {
              className: "month-nav__btn",
              attrs: { type: "button", "data-focus-key": "month-next", "aria-label": t(loc, "ui.history.nextMonth") },
              on: { click: () => shiftTo(1) },
            },
            [createIcon("chev", 16, 2)],
          ),
        ]),
        activeMode && history
          ? el("span", { className: "month-summary", text: plural(loc, "ui.history.monthMet", metCount) })
          : false,
      ]),
      el("div", { className: "gap-12" }),
    );

    if (!history && this.monthError) {
      body.appendChild(this.renderRangeRetry(loc, () => this.loadMonth()));
      return;
    }

    body.append(
      el(
        "div",
        { className: "cal-head", attrs: { "aria-hidden": "true" } },
        formatWeekdayShortHeaders(loc).map((label) => el("span", { text: label })),
      ),
      el("div", { className: "gap-6" }),
    );

    const gridRows = buildMonthGrid(this.monthYear, this.monthNum);
    const days = gridRows.flat();
    const tabbableDay = days.includes(this.selectedDay)
      ? this.selectedDay
      : days.includes(this.today)
        ? this.today
        : days.find((day) => day !== null);
    const dayButtons = new Map<Day, HTMLButtonElement>();
    const grid = el("div", {
      className: "cal-grid",
      attrs: { role: "grid", "aria-label": t(loc, "ui.history.calendarLabel") },
    });

    for (const rowDays of gridRows) {
      const row = el("div", { className: "cal-row", attrs: { role: "row" } });
      for (const day of rowDays) {
        if (!day) {
          row.appendChild(el("div", { className: "cal-cell", attrs: { role: "gridcell" } }));
          continue;
        }
        const stat = statsByDay.get(day);
        const dayNum = parseDay(day).day;
        const isToday = day === this.today;
        const isFuture = day > this.today;
        const isSelected = day === this.selectedDay;

        const classes = ["cal-day"];
        if (isFuture) classes.push("is-future");
        else if (activeMode && stat?.met) classes.push("is-met");
        else if (activeMode && stat && stat.goalMl !== null && stat.pureMl > 0) classes.push("is-below");
        if (isToday) classes.push("is-today");
        if (isSelected) classes.push("is-selected");

        const dayLabel = isToday
          ? `${dayNum} (${t(loc, "ui.history.today")})`
          : formatEntryDayLabel(loc, day, this.today);
        let aria = t(loc, "ui.history.monthDayAria", {
          day: dayLabel,
          pure: formatNumber(loc, stat?.pureMl ?? 0),
        });
        if (activeMode && stat?.goalMl) {
          aria = t(loc, stat.met ? "ui.history.monthDayMetAria" : "ui.history.monthDayBelowAria", {
            day: dayLabel,
            pure: formatNumber(loc, stat.pureMl),
            goal: formatNumber(loc, stat.goalMl),
          });
        }

        const btn = el("button", {
          className: classes.join(" "),
          text: String(dayNum),
          attrs: {
            type: "button",
            "data-focus-key": `cal-${day}`,
            "aria-label": aria,
            "aria-pressed": String(isSelected),
            tabindex: day === tabbableDay ? 0 : -1,
          },
          on: {
            click: () => {
              this.selectedDay = day;
              this.followingTodayDay = day === this.today;
              this.render();
            },
            keydown: (ev) => {
              let delta = 0;
              if (ev.key === "ArrowRight") delta = 1;
              else if (ev.key === "ArrowLeft") delta = -1;
              else if (ev.key === "ArrowDown") delta = 7;
              else if (ev.key === "ArrowUp") delta = -7;
              else return;
              ev.preventDefault();
              const targetDay = addDays(day, delta);
              const targetBtn = dayButtons.get(targetDay);
              if (targetBtn) {
                targetBtn.focus();
                targetBtn.click();
              }
            },
          },
        });
        dayButtons.set(day, btn);
        row.appendChild(el("div", { className: "cal-cell", attrs: { role: "gridcell" } }, [btn]));
      }
      grid.appendChild(row);
    }

    body.append(grid, el("div", { className: "gap-12" }));

    if (activeMode) {
      body.appendChild(
        el("div", { className: "legend" }, [
          el("span", { className: "legend__item" }, [
            el("span", { className: "legend__dot legend__dot--met", attrs: { "aria-hidden": "true" } }),
            t(loc, "ui.history.legendMet"),
          ]),
          el("span", { className: "legend__item" }, [
            el("span", { className: "legend__dot legend__dot--below", attrs: { "aria-hidden": "true" } }),
            t(loc, "ui.history.legendBelow"),
          ]),
        ]),
      );
    }

    if (history && days.includes(this.selectedDay)) this.renderDay(body, history, loc);
  }

  private addButton(loc: Locale): HTMLButtonElement {
    return el("button", {
      className: "btn btn--secondary btn--fill",
      text: t(loc, "ui.history.addEntry"),
      attrs: { type: "button", "data-focus-key": "history-add", disabled: this.pending || undefined },
      on: { click: () => this.startEdit() },
    });
  }

  private renderDay(body: HTMLElement, history: History, loc: Locale): void {
    if (this.selectedDay > this.today) return;
    const entries = history.entries.filter((e) => e.day === this.selectedDay);
    body.append(el("div", { className: "gap-12" }), this.renderEntryList(entries, loc));
    if (this.selectedDay >= localDayOf(Date.now() - MAX_AGE_MS)) {
      body.append(el("div", { className: "gap-12" }), this.addButton(loc));
    }
  }

  private renderNotices(body: HTMLElement, loc: Locale): void {
    if (!this.weekHistory) {
      if (this.weekError) body.appendChild(this.renderRangeRetry(loc, () => this.loadWeek()));
      return;
    }
    const notices = this.weekHistory.notices;
    if (notices.length === 0) {
      body.append(
        el("p", { className: "note note--body", text: t(loc, "ui.history.noticesEmpty") }),
        el("div", { className: "panel-spacer" }),
        el("p", { className: "note", text: t(loc, "ui.history.noticesFooter") }),
      );
      return;
    }

    const list = el("div", { className: "rows" });
    for (const notice of notices) {
      list.appendChild(
        el("div", { className: "notice-row" }, [
          el("span", { className: "notice-row__time", text: formatTime(loc, notice.attemptedMs) }),
          el("div", { className: "notice-row__body" }, [
            el("p", { className: "notice-row__msg", text: msg(loc, notice.messageId) }),
            el("p", { className: "notice-row__outcome", text: this.noticeOutcome(notice, loc) }),
          ]),
        ]),
      );
    }

    body.append(
      list,
      el("div", { className: "panel-spacer" }),
      el("p", { className: "note", text: t(loc, "ui.history.noticesFooter") }),
    );
  }

  private noticeOutcome(notice: Notice, loc: Locale): string {
    if (notice.status === "failed" || notice.status === "unknown" || notice.status === "reserved") {
      return t(loc, "ui.history.outcomeNotShown");
    }
    if (notice.response === "logged") {
      return notice.resolvedMs !== null
        ? t(loc, "ui.history.outcomeLoggedAt", { time: formatTime(loc, notice.resolvedMs) })
        : t(loc, "ui.history.outcomeLogged");
    }
    if (notice.response === "snoozed") return t(loc, "ui.history.outcomeSnoozed");
    if (notice.response === "ignored") return t(loc, "ui.history.outcomeIgnored");
    if (notice.response === "cancelled") return t(loc, "ui.history.outcomeCancelled");
    return t(loc, "ui.history.outcomeWaiting");
  }

  private renderEntryList(entries: Entry[], loc: Locale): HTMLElement {
    if (entries.length === 0) {
      return el("p", { className: "note", text: t(loc, "ui.history.noEntriesDay") });
    }
    const list = el("div", { className: "rows" });
    for (const entry of entries) {
      const name =
        entry.kind === "water"
          ? t(loc, "ui.history.water")
          : entry.label?.trim() || t(loc, "ui.history.otherDrink");
      const volText =
        entry.kind === "water"
          ? t(loc, "ui.history.mlValue", { ml: formatNumber(loc, entry.ml) })
          : t(loc, "ui.history.notCounted", { ml: formatNumber(loc, entry.ml) });

      list.appendChild(
        el(
          "button",
          {
            className: "entry-row",
            attrs: { type: "button", "data-focus-key": `entry-${entry.id}` },
            on: { click: () => this.startEdit(entry) },
          },
          [
            el("span", { className: "entry-row__time", text: formatTime(loc, entry.occurredMs) }),
            el("span", { className: "entry-row__name", text: name }),
            el("span", {
              className: entry.kind === "water" ? "entry-row__vol" : "entry-row__vol entry-row__vol--other",
              text: volText,
            }),
          ],
        ),
      );
    }
    return list;
  }

  private renderEdit(shell: HTMLElement, loc: Locale): void {
    const entry = this.editingEntry!;
    const { field: amountField } = createUnitField({
      id: "edit-entry-ml",
      value: this.editMlDraft,
      unit: "ml",
      min: "1",
      max: "5000",
      ariaLabel: t(loc, "ui.history.amountLabel"),
      onInput: (val) => {
        this.editMlDraft = val;
        this.validationMessage = null;
        this.syncError();
      },
    });

    const labelInput = el("input", {
      className: "field__input field__input--text",
      attrs: {
        id: "edit-entry-label",
        type: "text",
        placeholder: t(loc, "ui.history.drinkLabelPlaceholder"),
        value: this.editLabelDraft,
        "aria-label": t(loc, "ui.history.drinkLabel"),
      },
      on: {
        input: () => {
          this.editLabelDraft = labelInput.value;
        },
      },
    });
    labelInput.value = this.editLabelDraft;

    const adding = entry.occurredMs === null;
    const localDay = adding ? entry.day : localDayOf(entry.occurredMs);
    const dayLabel = adding
      ? new Intl.DateTimeFormat(loc, { dateStyle: "medium" }).format(new Date(localDay + "T12:00"))
      : formatEntryDayLabel(loc, localDay, this.today);
    const timeRows = el("div", { className: "rows" }, [
      createActionRow({
        label: t(loc, "ui.history.timeLabel"),
        value: t(loc, "ui.history.editTimeValue", { day: dayLabel, time: this.editTimeDraft }),
        focusKey: "edit-time-toggle",
        expanded: this.editTimeOpen,
        onClick: () => {
          this.editTimeOpen = !this.editTimeOpen;
          this.render();
        },
      }),
    ]);

    if (this.editTimeOpen) {
      const currentZone = Intl.DateTimeFormat().resolvedOptions().timeZone || (adding ? "UTC" : entry.zone);
      const timeInput = createTimeInput("edit-entry-time", this.editTimeDraft);
      timeInput.addEventListener("input", () => {
        if (parseTimeInput(timeInput.value) !== null) this.editTimeDraft = timeInput.value;
      });
      timeInput.addEventListener("change", () => {
        this.editTimeDraft = timeInput.value;
        this.render();
      });
      timeRows.appendChild(
        el("div", { className: "row-expand" }, [
          el("div", { className: "row-expand__item" }, [
            el("label", {
              className: "row-expand__label",
              text: t(loc, "ui.history.timeLabel"),
              attrs: { for: "edit-entry-time" },
            }),
            timeInput,
            el("p", {
              className: "note",
              text: t(loc, "ui.history.timeZoneNote", { zone: currentZone }),
            }),
          ]),
        ]),
      );
    }

    const body = el("div", { className: "panel-body" }, [
      this.errorBanner.el,
      el("h1", { className: "panel-title", text: t(loc, adding ? "ui.history.addEntry" : "ui.history.editTitle") }),
      el("div", { className: "gap-16" }),
      createSegmented({
        ariaLabel: t(loc, "ui.history.entryType"),
        focusKey: "history-entry-kind",
        selected: this.editKind,
        items: [
          { value: "water", label: t(loc, "ui.history.water") },
          { value: "other", label: t(loc, "ui.history.otherDrink") },
        ],
        onSelect: (kind) => {
          this.editKind = kind;
          renderSegmentSelection(this.container, `history-entry-kind-${kind}`, () => this.render());
        },
      }),
      el("div", { className: "gap-14" }),
      amountField,
      this.editKind === "other" ? el("div", { className: "gap-10" }) : false,
      this.editKind === "other" ? el("div", { className: "field" }, [labelInput]) : false,
      el("div", { className: "gap-10" }),
      timeRows,
      el("div", { className: "gap-8" }),
      !adding && el("p", { className: "note", text: t(loc, "ui.history.editNote") }),
      el("div", { className: "panel-spacer" }),
    ]);

    const footer = el("div", { className: "panel-footer" }, [
      !adding && el("button", {
        className: "btn btn--danger-soft btn--fill",
        text: t(loc, "ui.history.deleteEntry"),
        attrs: { type: "button", disabled: this.pending || undefined },
        on: { click: () => this.deleteEditing() },
      }),
      el("div", { className: "actions-row" }, [
        el("button", {
          className: "btn btn--secondary",
          text: t(loc, "ui.history.cancel"),
          attrs: { type: "button", disabled: this.pending || undefined },
          on: {
            click: () => {
              this.editingEntry = null;
              this.actionError = null;
              this.validationMessage = null;
              this.render();
              // Loads are skipped while the form is open.
              void this.loadData().then(() => {
                if (!this.editingEntry) this.render(false);
              });
            },
          },
        }),
        el("button", {
          className: "btn btn--primary",
          text: t(loc, "ui.history.save"),
          attrs: { type: "button", disabled: this.pending || undefined },
          on: { click: () => this.saveEdit() },
        }),
      ]),
    ]);

    shell.append(body, footer);
  }
}
