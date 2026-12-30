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
  clear,
  combineDayAndTime,
  createSegmented,
  el,
  extractLocalTimeInput,
  monthRange,
  parseDay,
  shiftMonth,
} from "../shared/dom";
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
  plural,
  t,
  toErrorCode,
} from "../shared/i18n";
import type { SnapshotStore } from "../shared/store";

type HistoryTab = "week" | "month" | "notices";

export class HistoryView {
  private readonly container: HTMLElement;
  private readonly store: SnapshotStore;
  private tab: HistoryTab = "week";
  private selectedDay: Day = "2026-12-30";
  private monthYear = 2026;
  private monthNum = 12;
  private weekHistory: History | null = null;
  private monthHistory: History | null = null;
  private editingEntry: Entry | null = null;
  private editKind: Kind = "water";
  private editMlDraft = "";
  private editLabelDraft = "";
  private editTimeDraft = "";
  private editTimeOpen = false;
  private errorCode: ErrorCode | null = null;
  private validationMessage: string | null = null;
  private pending = false;
  private userSwitchedTab = false;
  private initialized = false;

  constructor(container: HTMLElement, store: SnapshotStore) {
    this.container = container;
    this.store = store;
  }

  private get locale(): Locale {
    return this.store.snapshot?.locale ?? "pt-BR";
  }

  private get today(): Day {
    return this.store.snapshot?.day ?? "2026-12-30";
  }

  async mount(): Promise<void> {
    const snap = this.store.snapshot;
    if (snap) {
      this.selectedDay = snap.day;
      const parts = parseDay(snap.day);
      this.monthYear = parts.year;
      this.monthNum = parts.month;
    }

    if (import.meta.env.DEV || import.meta.env.MODE === "mock") {
      const tabParam = new URLSearchParams(window.location.search).get("tab");
      if (tabParam === "month" || tabParam === "notices" || tabParam === "week") {
        this.tab = tabParam;
        this.userSwitchedTab = true;
      }
      await this.loadData();
      if (tabParam === "edit" && this.weekHistory?.entries.length) {
        const target = this.weekHistory.entries.find((e) => e.day === this.today && e.kind === "water") ?? this.weekHistory.entries[0]!;
        this.startEdit(target);
      }
    } else {
      await this.loadData();
    }
    this.initialized = true;
    this.render();
  }

  onSnapshot(): void {
    if (!this.initialized) return;
    if (!this.editingEntry) {
      void this.loadData().then(() => this.render());
    }
  }

  private async loadData(): Promise<void> {
    this.errorCode = null;
    try {
      const weekFrom = addDays(this.today, -6);
      const { from, to } = monthRange(this.monthYear, this.monthNum);
      const [week, month] = await Promise.all([
        call("get_history", { from: weekFrom, to: this.today }),
        call("get_history", { from, to }),
      ]);
      this.weekHistory = week;
      this.monthHistory = month;
    } catch (err) {
      this.errorCode = toErrorCode(err);
    }
  }

  private async loadMonthOnly(): Promise<void> {
    this.errorCode = null;
    try {
      const { from, to } = monthRange(this.monthYear, this.monthNum);
      this.monthHistory = await call("get_history", { from, to });
    } catch (err) {
      this.errorCode = toErrorCode(err);
    }
  }

  private startEdit(entry: Entry): void {
    this.editingEntry = entry;
    this.editKind = entry.kind;
    this.editMlDraft = String(entry.ml);
    this.editLabelDraft = entry.label ?? "";
    this.editTimeDraft = extractLocalTimeInput(entry.occurredMs);
    this.editTimeOpen = false;
    this.errorCode = null;
    this.validationMessage = null;
    this.render();
  }

  private async saveEdit(): Promise<void> {
    const entry = this.editingEntry;
    if (!entry || this.pending) return;
    const ml = Math.round(Number(this.editMlDraft));
    if (!Number.isFinite(ml) || ml < 1 || ml > 5000) {
      this.validationMessage = t(this.locale, "ui.widget.invalidVolume");
      this.render();
      return;
    }
    const occurredMs = combineDayAndTime(entry.day, this.editTimeDraft);
    if (occurredMs === null) {
      this.validationMessage = t(this.locale, "ui.error.invalidInput");
      this.render();
      return;
    }

    this.pending = true;
    this.errorCode = null;
    const startGen = this.store.generation;
    try {
      const label = this.editKind === "other" && this.editLabelDraft.trim() ? this.editLabelDraft.trim() : null;
      const snap = await call("edit_entry", {
        edit: { id: entry.id, kind: this.editKind, ml, label, occurredMs },
      });
      this.store.applyMutationResult(snap, startGen);
      this.editingEntry = null;
      announce(t(this.locale, "ui.history.saved"));
      await this.loadData();
    } catch (err) {
      this.errorCode = toErrorCode(err);
    } finally {
      this.pending = false;
      this.render();
    }
  }

  private async deleteEditing(): Promise<void> {
    const entry = this.editingEntry;
    if (!entry || this.pending) return;
    this.pending = true;
    this.errorCode = null;
    const startGen = this.store.generation;
    try {
      const snap = await call("delete_entry", { id: entry.id });
      this.store.applyMutationResult(snap, startGen);
      this.editingEntry = null;
      announce(t(this.locale, "ui.history.deleted"));
      await this.loadData();
    } catch (err) {
      this.errorCode = toErrorCode(err);
    } finally {
      this.pending = false;
      this.render();
    }
  }

  private async logQuickFromEmpty(): Promise<void> {
    const snap = this.store.snapshot;
    if (!snap || this.pending) return;
    this.pending = true;
    const id =
      typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
        ? crypto.randomUUID()
        : `h-${Date.now()}-${Math.random().toString(16).slice(2, 10)}`;
    const startGen = this.store.generation;
    try {
      const next = await call("add_entry", {
        entry: { id, kind: "water", ml: snap.quickMl, label: null, occurredMs: null },
      });
      this.store.applyMutationResult(next, startGen);
      announce(t(this.locale, "ui.widget.loggedMl", { ml: formatNumber(this.locale, snap.quickMl) }));
      await this.loadData();
    } catch (err) {
      this.errorCode = toErrorCode(err);
    } finally {
      this.pending = false;
      this.render();
    }
  }

  private renderError(): HTMLElement | null {
    if (this.validationMessage) {
      return el("p", { className: "panel-error-box", text: this.validationMessage, attrs: { role: "alert" } });
    }
    if (this.errorCode) {
      const text = errorText(this.locale, this.errorCode);
      if (text) return el("p", { className: "panel-error-box", text, attrs: { role: "alert" } });
    }
    return null;
  }

  render(): void {
    const snap = this.store.snapshot;
    const loc = this.locale;
    clear(this.container);

    const shell = el("main", { className: "panel-shell" });
    if (this.editingEntry) {
      this.renderEdit(shell, loc);
      this.container.appendChild(shell);
      return;
    }

    const isEmpty =
      !this.userSwitchedTab &&
      this.tab === "week" &&
      this.weekHistory !== null &&
      this.weekHistory.entries.length === 0 &&
      this.weekHistory.notices.length === 0;

    if (isEmpty && snap) {
      append(
        shell,
        this.renderError(),
        el("h1", { className: "panel-title", text: t(loc, "ui.history.title") }),
        el("div", { className: "empty-state" }, [
          el("h2", { className: "empty-state__title", text: t(loc, "ui.history.emptyTitle") }),
          el("p", { className: "empty-state__sub", text: t(loc, "ui.history.emptySub") }),
          el("button", {
            className: "btn btn--primary",
            text: t(loc, "ui.history.emptyAction", { ml: formatNumber(loc, snap.quickMl) }),
            attrs: { type: "button", disabled: this.pending || undefined },
            on: { click: () => void this.logQuickFromEmpty() },
          }),
        ]),
      );
      this.container.appendChild(shell);
      return;
    }

    const header = el("div", { className: "panel-header" }, [
      el("h1", { className: "panel-title", text: t(loc, "ui.history.title") }),
      createSegmented({
        ariaLabel: t(loc, "ui.history.tabsLabel"),
        role: "tablist",
        compact: true,
        selected: this.tab,
        items: [
          { value: "week", label: t(loc, "ui.history.tabWeek") },
          { value: "month", label: t(loc, "ui.history.tabMonth") },
          { value: "notices", label: t(loc, "ui.history.tabNotices") },
        ],
        onSelect: (next) => {
          this.tab = next;
          this.userSwitchedTab = true;
          this.render();
        },
      }),
    ]);

    const body = el("div", { className: "panel-body", attrs: { role: "tabpanel" } });
    if (this.tab === "week") this.renderWeek(body, loc, snap);
    else if (this.tab === "month") this.renderMonth(body, loc, snap);
    else this.renderNotices(body, loc);

    append(shell, this.renderError(), header, body);
    this.container.appendChild(shell);
  }

  private renderWeek(body: HTMLElement, loc: Locale, snap: Snapshot | null): void {
    const history = this.weekHistory;
    if (!history) return;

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

    // Build 7 bar buttons from oldest to today.
    const maxPure = Math.max(
      1,
      ...history.days.map((d) => Math.max(d.pureMl, d.goalMl ?? 0)),
    );
    const chart = el("div", { className: "week-chart" });
    for (const dayStat of history.days) {
      const denom = activeMode && dayStat.goalMl ? dayStat.goalMl : maxPure;
      const pct = Math.min(100, Math.round((dayStat.pureMl / denom) * 100));
      const isSelected = dayStat.day === this.selectedDay;
      const dayLabel =
        dayStat.day === this.today
          ? t(loc, "ui.history.today")
          : formatWeekdayNarrow(loc, dayStat.day);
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

      chart.appendChild(
        el(
          "button",
          {
            className: isSelected ? "week-day is-selected" : "week-day",
            attrs: { type: "button", "aria-pressed": String(isSelected), "aria-label": aria },
            on: {
              click: () => {
                this.selectedDay = dayStat.day;
                this.render();
              },
            },
          },
          [
            el("span", { className: "week-day__glass" }, [fill]),
            el("span", { className: "week-day__label", text: dayLabel }),
          ],
        ),
      );
    }

    body.append(chart, el("div", { className: "gap-12" }));

    const dayEntries = history.entries.filter((e) => e.day === this.selectedDay);
    body.appendChild(this.renderEntryList(dayEntries, loc));
  }

  private renderMonth(body: HTMLElement, loc: Locale, snap: Snapshot | null): void {
    const history = this.monthHistory;
    if (!history) return;
    const activeMode = snap?.mode === "active";
    const statsByDay = new Map(history.days.map((d) => [d.day, d]));
    const metCount = history.days.filter((d) => d.met).length;
    const refYear = parseDay(this.today).year;

    const prevBtn = el(
      "button",
      {
        className: "month-nav__btn",
        attrs: { type: "button", "aria-label": t(loc, "ui.history.prevMonth") },
        on: {
          click: () => {
            const next = shiftMonth(this.monthYear, this.monthNum, -1);
            this.monthYear = next.year;
            this.monthNum = next.month;
            void this.loadMonthOnly().then(() => this.render());
          },
        },
      },
      [createIcon("chevLeft", 16, 2)],
    );

    const nextBtn = el(
      "button",
      {
        className: "month-nav__btn",
        attrs: { type: "button", "aria-label": t(loc, "ui.history.nextMonth") },
        on: {
          click: () => {
            const next = shiftMonth(this.monthYear, this.monthNum, 1);
            this.monthYear = next.year;
            this.monthNum = next.month;
            void this.loadMonthOnly().then(() => this.render());
          },
        },
      },
      [createIcon("chev", 16, 2)],
    );

    body.append(
      el("div", { className: "month-bar" }, [
        el("div", { className: "month-nav" }, [
          prevBtn,
          el("h2", { className: "month-title", text: formatMonthTitle(loc, this.monthYear, this.monthNum, refYear) }),
          nextBtn,
        ]),
        activeMode
          ? el("span", { className: "month-summary", text: plural(loc, "ui.history.monthMet", metCount) })
          : false,
      ]),
      el("div", { className: "gap-12" }),
      el(
        "div",
        { className: "cal-head", attrs: { "aria-hidden": "true" } },
        formatWeekdayShortHeaders(loc).map((label) => el("span", { text: label })),
      ),
      el("div", { className: "gap-6" }),
    );

    const gridRows = buildMonthGrid(this.monthYear, this.monthNum);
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
            "aria-label": aria,
            "aria-pressed": String(isSelected),
            tabindex: isSelected || (isToday && !statsByDay.has(this.selectedDay)) ? 0 : -1,
          },
          on: {
            click: () => {
              this.selectedDay = day;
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
                this.selectedDay = targetDay;
                dayButtons.forEach((b, k) => {
                  b.tabIndex = k === targetDay ? 0 : -1;
                });
                targetBtn.focus();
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

    const dayEntries = history.entries.filter((e) => e.day === this.selectedDay);
    if (dayEntries.length > 0) {
      body.append(el("div", { className: "gap-12" }), this.renderEntryList(dayEntries, loc));
    }
  }

  private renderNotices(body: HTMLElement, loc: Locale): void {
    const notices = this.weekHistory?.notices ?? [];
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
            attrs: { type: "button" },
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
    const amountInput = el("input", {
      className: "field__input",
      attrs: {
        id: "edit-entry-ml",
        type: "number",
        inputmode: "numeric",
        min: "1",
        max: "5000",
        value: this.editMlDraft,
        "aria-label": t(loc, "ui.history.amountLabel"),
      },
      on: {
        input: () => {
          this.editMlDraft = amountInput.value;
          this.validationMessage = null;
        },
      },
    });
    amountInput.value = this.editMlDraft;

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

    const dayLabel = formatEntryDayLabel(loc, entry.day, this.today);
    const timeRow = el(
      "button",
      {
        className: "row row--button",
        attrs: { type: "button", "aria-expanded": String(this.editTimeOpen) },
        on: {
          click: () => {
            this.editTimeOpen = !this.editTimeOpen;
            this.render();
          },
        },
      },
      [
        el("span", { className: "row__label", text: t(loc, "ui.history.timeLabel") }),
        el("span", { className: "row__value" }, [
          t(loc, "ui.history.editTimeValue", { day: dayLabel, time: this.editTimeDraft }),
          createIcon("chev", 14, 2),
        ]),
      ],
    );

    const timeRows = el("div", { className: "rows" }, [timeRow]);
    if (this.editTimeOpen) {
      const timeInput = el("input", {
        className: "time-input",
        attrs: { id: "edit-entry-time", type: "time", value: this.editTimeDraft },
        on: {
          change: () => {
            this.editTimeDraft = timeInput.value;
            this.render();
          },
        },
      });
      timeInput.value = this.editTimeDraft;
      timeRows.appendChild(
        el("div", { className: "row-expand" }, [
          el("div", { className: "row-expand__item" }, [
            el("label", { className: "row-expand__label", text: t(loc, "ui.history.timeLabel"), attrs: { for: "edit-entry-time" } }),
            timeInput,
          ]),
        ]),
      );
    }

    const body = el("div", { className: "panel-body" }, [
      this.renderError() ?? false,
      el("h1", { className: "panel-title", text: t(loc, "ui.history.editTitle") }),
      el("div", { className: "gap-16" }),
      createSegmented({
        ariaLabel: t(loc, "ui.history.entryType"),
        selected: this.editKind,
        items: [
          { value: "water", label: t(loc, "ui.history.water") },
          { value: "other", label: t(loc, "ui.history.otherDrink") },
        ],
        onSelect: (kind) => {
          this.editKind = kind;
          this.render();
        },
      }),
      el("div", { className: "gap-14" }),
      el("div", { className: "field" }, [
        amountInput,
        el("span", { className: "field__unit", text: "ml" }),
      ]),
      this.editKind === "other"
        ? el("div", { className: "gap-10" })
        : false,
      this.editKind === "other"
        ? el("div", { className: "field" }, [labelInput])
        : false,
      el("div", { className: "gap-10" }),
      timeRows,
      el("div", { className: "gap-8" }),
      el("p", { className: "note", text: t(loc, "ui.history.editNote") }),
      el("div", { className: "panel-spacer" }),
    ]);

    const footer = el("div", { className: "panel-footer" }, [
      el("button", {
        className: "btn btn--danger-soft btn--fill",
        text: t(loc, "ui.history.deleteEntry"),
        attrs: { type: "button", disabled: this.pending || undefined },
        on: { click: () => void this.deleteEditing() },
      }),
      el("div", { className: "actions-row" }, [
        el("button", {
          className: "btn btn--secondary",
          text: t(loc, "ui.history.cancel"),
          attrs: { type: "button", disabled: this.pending || undefined },
          on: {
            click: () => {
              this.editingEntry = null;
              this.errorCode = null;
              this.validationMessage = null;
              this.render();
            },
          },
        }),
        el("button", {
          className: "btn btn--primary",
          text: t(loc, "ui.history.save"),
          attrs: { type: "button", disabled: this.pending || undefined },
          on: { click: () => void this.saveEdit() },
        }),
      ]),
    ]);

    shell.append(body, footer);
  }
}
