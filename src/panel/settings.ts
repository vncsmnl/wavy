import { pauseEditor } from "../shared/pause";
import { call } from "../shared/api";
import type {
  Alert,
  ErrorCode,
  FullSettings,
  ImportPreview,
  Level,
  Locale,
  PauseFor,
  PausePreset,
  Preferences,
  Weekend,
} from "../shared/contract";
import {
  announce,
  captureFocus,
  clear,
  createSegmented,
  createSwitch,
  el,
} from "../shared/dom";
import {
  afterPress,
  trackPress,
  createActionRow,
  createSelectRow,
  createTimeRangeFields,
  createTimeRangeRows,
  createUnitField,
  createErrorBanner,
  renderErrorShell,
  restoreViewFocus,
} from "../shared/fields";
import { createIcon } from "../shared/icons";
import {
  errorText,
  formatMinutes,
  formatNumber,
  plural,
  t,
  toErrorCode,
  tWhen,
} from "../shared/i18n";
import type { SnapshotStore } from "../shared/store";
import { breakKinds } from "../shared/breaks";
import { renderSegmentSelection } from "./segment-arrival";
import { GoalForm, type GoalHost } from "./settings-goal";

type PrefChange = Partial<Preferences> | ((prefs: Preferences) => Partial<Preferences>);

type SettingsScreen = "main" | "goal" | "reminders" | "data" | "erase";

export class SettingsView implements GoalHost {
  readonly container: HTMLElement;
  readonly store: SnapshotStore;
  readonly errorBanner = createErrorBanner();
  private screen: SettingsScreen = "main";
  private lastScreen: SettingsScreen | null = null;
  private settings: FullSettings | null = null;
  private wakeDraft = "07:00";
  private sleepDraft = "23:00";
  private checkResult: "current" | "failedCheck" | null = null;
  private weekendDraft = { wake: "", sleep: "" };
  private wakeOpen = false;
  private readonly goalForm = new GoalForm(this);
  private previewGeneration = 0;
  private importPreview: ImportPreview | null = null;
  errorCode: ErrorCode | null = null;
  private toast: string | null = null;
  private shownSwitches: { sound: boolean; autostart: boolean } | null = null;
  private shownToast: string | null = null;
  private shownImportPreview: ImportPreview | null = null;
  pending = false;
  private checking = false;
  private pauseDraft: string | null = null;
  private glassDraft: string | null = null;
  private queuedPrefs: PrefChange[] = [];
  private disposed = false;

  constructor(container: HTMLElement, store: SnapshotStore) {
    this.container = container;
    this.store = store;
  }

  dispose(): void {
    this.disposed = true;
    this.dismissPreview();
  }

  private dismissPreview(): void {
    this.previewGeneration++;
    if (this.importPreview) {
      void call("discard_import", { token: this.importPreview.token }).catch(() => {});
      this.importPreview = null;
    }
  }

  isAlive(): boolean {
    return !this.disposed && this.container.isConnected;
  }

  syncError(): void {
    this.errorBanner.set(this.errorCode ? errorText(this.locale, this.errorCode) : null, this.errorCode);
  }

  showExternalError(code: ErrorCode): void {
    if (!this.isAlive() || code === "cancelled") return;
    this.errorCode = code;
    this.syncError();
  }

  onSnapshot(): void {
    if (!document.activeElement?.matches("input, select")) {
      this.render();
    }
  }

  get locale(): Locale {
    return this.store.snapshot?.locale ?? "pt-BR";
  }

  runTask(
    task: () => Promise<void>,
    opts: { lock?: boolean; ignoreCancelled?: boolean; segmentArrival?: string } = {},
  ): void {
    if (opts.lock && this.pending) return;
    if (opts.lock) {
      this.pending = true;
      this.errorCode = null;
      this.render();
    }
    void task()
      .catch((err) => {
        if (!this.isAlive()) return;
        const code = toErrorCode(err);
        if (opts.ignoreCancelled && code === "cancelled") return;
        this.errorCode = code;
      })
      .finally(() => {
        if (opts.lock) this.pending = false;
        // Edits already made are sent even when the view is gone.
        if (opts.lock && this.queuedPrefs.length) {
          this.flushPrefs();
          return;
        }
        if (!this.isAlive()) return;
        if (opts.segmentArrival) {
          renderSegmentSelection(this.container, opts.segmentArrival, () => this.render());
        } else this.render();
      });
  }

  async mount(): Promise<void> {
    this.errorCode = null;
    try {
      const settings = await call("get_settings");
      if (!this.isAlive()) return;
      this.settings = settings;
      this.resetHourDrafts(settings.preferences);
      this.goalForm.reset(settings);
      if (import.meta.env.DEV || import.meta.env.MODE === "mock") {
        const s = new URLSearchParams(window.location.search).get("screen");
        if (s === "reminders" || s === "goal" || s === "data" || s === "erase" || s === "main") {
          this.screen = s;
        }
      }
    } catch (err) {
      if (!this.isAlive()) return;
      this.errorCode = toErrorCode(err);
    }
    this.render();
  }

  private resetHourDrafts({ wakeMin, sleepMin, weekend }: Preferences): void {
    this.wakeDraft = formatMinutes(wakeMin);
    this.sleepDraft = formatMinutes(sleepMin);
    if (weekend.mode === "own") {
      this.weekendDraft = {
        wake: formatMinutes(weekend.wakeMin),
        sleep: formatMinutes(weekend.sleepMin),
      };
    }
  }

  private changePrefs(change: PrefChange, segmentArrival?: string): void {
    this.queuedPrefs.push(change);
    if (!this.pending) this.flushPrefs(segmentArrival);
  }

  private flushPrefs(segmentArrival?: string): void {
    const changes = this.queuedPrefs;
    this.queuedPrefs = [];
    this.runTask(
      async () => {
        // Apply nested edits in order against the latest saved values. A closed view may hold old ones.
        let next = this.isAlive() && this.settings
          ? this.settings.preferences
          : (await call("get_settings")).preferences;
        for (const change of changes) {
          next = { ...next, ...(typeof change === "function" ? change(next) : change) };
        }
        const startGen = this.store.generation;
        const snap = await call("save_preferences", { preferences: next }).catch((err) => {
          if (this.settings) this.resetHourDrafts(this.settings.preferences);
          throw err;
        });
        if (!this.isAlive()) return;
        this.store.applyMutationResult(snap, startGen);
        const updated = await call("get_settings").catch((err) => {
          // The save went through, so later edits must build on it.
          if (this.settings) this.settings = { ...this.settings, preferences: next };
          throw err;
        });
        if (!this.isAlive()) return;
        if (this.glassDraft === String(updated.preferences.quickMl) &&
            this.settings?.preferences.quickMl !== updated.preferences.quickMl) {
          this.glassDraft = null;
        }
        this.settings = updated;
        this.resetHourDrafts(updated.preferences);
        this.toast = t(this.locale, "ui.settings.saved");
        announce(this.toast);
      },
      { lock: true, segmentArrival },
    );
  }

  closeGoal(saved?: FullSettings): void {
    if (saved) this.settings = saved;
    if (this.settings) this.goalForm.reset(this.settings);
    this.screen = "main";
    if (saved) {
      this.toast = t(this.locale, "ui.settings.saved");
      announce(this.toast);
      return;
    }
    this.errorCode = null;
    this.render();
  }

  render(): void {
    if (!this.isAlive()) return;
    const loc = this.locale;
    if (!this.settings) {
      // Still loading. A push from the engine must not look like a failure.
      if (!this.errorCode) return;
      const message =
        (this.errorCode ? errorText(loc, this.errorCode) : null) ?? t(loc, "ui.error.internal");
      renderErrorShell(this.container, message, t(loc, "ui.common.retry"), () => void this.mount());
      return;
    }

    const savedFocus = captureFocus(this.container);
    const screenChanged = this.lastScreen !== this.screen;

    clear(this.container);
    this.syncError();
    const shell = el("main", { className: "panel-shell" });

    if (this.screen === "main") this.renderMain(shell, loc, this.settings);
    else if (this.screen === "goal") this.goalForm.render(shell, loc);
    else if (this.screen === "reminders") this.renderReminders(shell, loc, this.settings);
    else if (this.screen === "data") this.renderData(shell, loc);
    else this.renderErase(shell, loc);

    if (this.screen === "main") {
      const switches = { sound: this.settings.preferences.sound, autostart: this.settings.autostart };
      for (const key of ["sound", "autostart"] as const) {
        if (this.shownSwitches && this.shownSwitches[key] !== switches[key]) {
          shell.querySelector(`[data-focus-key="settings-${key}"]`)?.setAttribute("data-slide", "");
        }
      }
      this.shownSwitches = switches;
    } else {
      this.shownSwitches = null;
    }
    this.shownToast = shell.querySelector(".status-toast") ? this.toast : null;
    this.shownImportPreview = this.screen === "data" ? this.importPreview : null;
    if (this.lastScreen && screenChanged) {
      const depth = { main: 0, goal: 1, reminders: 1, data: 1, erase: 2 };
      shell.dataset.settingsEnter = depth[this.screen] > depth[this.lastScreen] ? "forward" : "back";
    }
    this.lastScreen = this.screen;
    this.container.appendChild(shell);
    restoreViewFocus(this.container, shell, savedFocus, screenChanged && savedFocus !== null);
  }

  private renderMain(shell: HTMLElement, loc: Locale, settings: FullSettings): void {
    const { preferences } = settings;
    const snap = this.store.snapshot;

    const callouts: HTMLElement[] = [];
    if (!settings.tray) {
      callouts.push(
        el("div", { className: "callout" }, [
          el("p", { className: "callout__text", text: t(loc, "ui.settings.noTrayNote") }),
        ]),
      );
    }
    if (settings.notifications !== "granted") {
      const messageKey =
        settings.notifications === "denied"
          ? "ui.settings.notifDenied"
          : settings.notifications === "unsupported"
            ? "ui.settings.notifUnsupported"
            : "ui.settings.notifUnknown";
      callouts.push(
        el("div", { className: "callout" }, [
          el("div", { className: "callout__row" }, [
            el("p", { className: "callout__title", text: t(loc, "ui.settings.notifPermissionLabel") }),
            settings.notifications === "unknown"
              ? el("button", {
                  className: "btn btn--secondary",
                  text: t(loc, "ui.settings.notifAllow"),
                  attrs: { type: "button", "data-focus-key": "notif-allow", disabled: this.pending || undefined },
                  on: {
                    click: () =>
                      this.runTask(
                        async () => {
                          await call("request_notifications");
                          if (!this.isAlive()) return;
                          this.settings = await call("get_settings");
                        },
                        { lock: true },
                      ),
                  },
                })
              : false,
          ]),
          el("p", { className: "callout__text", text: t(loc, messageKey) }),
        ]),
      );
    }

    const pause = (duration: PauseFor) =>
      this.runTask(async () => {
        const startGen = this.store.generation;
        const nextSnap = await call("pause", { duration });
        if (!this.isAlive()) return;
        if (typeof duration === "object") this.pauseDraft = null;
        this.store.applyMutationResult(nextSnap, startGen);
        this.errorCode = null;
      });
    const editor = pauseEditor(loc, pause, this.pauseDraft ?? "");
    editor.form.hidden = this.pauseDraft === null;
    editor.input.addEventListener("input", () => {
      if (!editor.form.hidden) this.pauseDraft = editor.input.value;
    });
    shell.addEventListener("keydown", (event) => {
      if (event.key !== "Escape" || this.pauseDraft === null) return;
      event.preventDefault();
      editor.form.hidden = true;
      this.pauseDraft = null;
      this.render();
      this.container.querySelector<HTMLSelectElement>("#set-pause")?.focus();
    });
    const glasses = [150, 250, 350, 500, 750, 1000];
    const custom = this.glassDraft !== null || !glasses.includes(preferences.quickMl);
    const { field, input } = createUnitField({
      id: "quick-ml",
      ariaLabel: t(loc, "ui.widget.amountLabel"),
      unit: t(loc, "ui.settings.ml"),
      value: this.glassDraft ?? String(preferences.quickMl),
      min: "1", max: "5000", step: "1",
      onInput: (value) => { this.glassDraft = value; },
      onChange: (value, control) => {
        this.glassDraft = value;
        if (control.reportValidity() && control.valueAsNumber !== preferences.quickMl) {
          const quickMl = control.valueAsNumber;
          afterPress(() => {
            if (this.isAlive() && this.glassDraft === value) this.changePrefs({ quickMl });
          });
        }
      },
    });
    input.addEventListener("keydown", (event) => {
      if (event.key === "Enter" && !event.isComposing) input.dispatchEvent(new Event("change"));
    });
    trackPress(input);
    input.required = true;
    field.hidden = !custom;
    const interval = snap?.intervalMin;
    const duration = interval ? [
      interval >= 60 ? t(loc, "ui.settings.hours", { hours: Math.floor(interval / 60) }) : "",
      interval % 60 ? t(loc, "ui.settings.minutes", { minutes: interval % 60 }) : "",
    ].filter(Boolean).join(" ") : "";

    type PauseChoice = PausePreset | "current" | "until";
    const timedPause = snap?.paused && snap.paused.untilMs !== null ? snap.paused.untilMs : null;
    const pauseOptions: { value: PauseChoice; label: string }[] = [
      ...(timedPause !== null
        ? [{ value: "current" as const, label: tWhen(loc, "ui.settings.pauseUntil", timedPause, snap!) }]
        : []),
      { value: "off", label: t(loc, "ui.settings.pauseOff") },
      { value: "30m", label: t(loc, "ui.settings.pause30m") },
      { value: "1h", label: t(loc, "ui.settings.pause1h") },
      { value: "2h", label: t(loc, "ui.settings.pause2h") },
      { value: "tomorrow", label: t(loc, "ui.settings.pauseTomorrow") },
      { value: "forever", label: t(loc, "ui.settings.pauseForever") },
      { value: "until", label: t(loc, "ui.settings.until") },
    ];
    const currentPause: PauseChoice = timedPause !== null
      ? "current"
      : snap?.paused
        ? "forever"
        : "off";

    const goalSummary =
      settings.goal?.pureMl !== null && settings.goal?.pureMl !== undefined
        ? t(loc, "ui.settings.goalValueMl", { ml: formatNumber(loc, settings.goal.pureMl) })
        : t(loc, "ui.settings.goalValueOff");

    const enabled = (["water", ...breakKinds] as const).filter((kind) =>
      (kind === "water" ? preferences.waterAlert : preferences.breaks[kind].alert) !== "off");
    const list = new Intl.ListFormat(loc).format(enabled.map((kind) => t(loc, `ui.breaks.${kind}`).toLocaleLowerCase(loc)));
    const reminderSummary = enabled.length === 0 ? t(loc, "ui.breaks.allOff")
      : enabled.length === 1 ? t(loc, "ui.breaks.only", { name: list })
      : list.charAt(0).toLocaleUpperCase(loc) + list.slice(1);

    const rows = el("div", { className: "rows" }, [
      createActionRow({
        label: t(loc, "ui.breaks.title"),
        value: reminderSummary,
        focusKey: "nav-reminders",
        onClick: () => {
          this.screen = "reminders";
          this.errorCode = null;
          this.toast = null;
          this.render();
        },
      }),
      el("div", { className: "row" }, [
        el("span", { className: "row__label", text: t(loc, "ui.settings.sound") }),
        createSwitch(
          preferences.sound,
          t(loc, "ui.settings.sound"),
          () => this.changePrefs((prefs) => ({ sound: !prefs.sound })),
          "settings-sound",
        ),
      ]),
      createSelectRow({
        id: "set-pause",
        label: t(loc, "ui.settings.pause"),
        options: pauseOptions,
        selected: this.pauseDraft !== null ? "until" : currentPause,
        onChange: (duration) => {
          if (duration === "until") {
            this.pauseDraft = editor.input.value;
            editor.show();
            return;
          }
          this.pauseDraft = null;
          editor.form.hidden = true;
          if (duration !== "current") pause(duration);
        },
      }),
      editor.form,
      createSelectRow({
        id: "set-snooze",
        label: t(loc, "ui.settings.snoozeFor"),
        options: [10, 15, 20, 30].map((m) => ({
          value: String(m),
          label: t(loc, "ui.settings.snoozeOption", { min: m }),
        })),
        selected: String(preferences.snoozeMin),
        onChange: (val) => this.changePrefs({ snoozeMin: Number(val) }),
      }),
      createSelectRow({
        id: "set-quick",
        label: t(loc, "ui.settings.quickGlass"),
        options: [...glasses.map((ml) => ({
          value: String(ml),
          label: t(loc, "ui.settings.quickOption", { ml: formatNumber(loc, ml) }),
        })), { value: "custom", label: t(loc, "ui.settings.customGlass") }],
        selected: custom ? "custom" : String(preferences.quickMl),
        onChange: (val) => {
          field.hidden = val !== "custom";
          this.glassDraft = field.hidden ? null : input.value;
          if (field.hidden) this.changePrefs({ quickMl: Number(val) });
          else { input.focus(); input.select(); }
        },
      }),
      field,
      duration && preferences.waterAlert !== "off"
        ? el("p", { className: "row", text: t(loc, "ui.settings.frequency", { duration }) })
        : false,
      createActionRow({
        label: t(loc, "ui.settings.goalAndProfile"),
        value: goalSummary,
        focusKey: "nav-goal",
        onClick: () => {
          this.goalForm.reset(settings);
          this.screen = "goal";
          this.errorCode = null;
          this.toast = null;
          this.render();
        },
      }),
      ...createTimeRangeRows({
        toggleKey: "set-wake-toggle",
        rowLabel: t(loc, "ui.settings.wakeSleep"),
        rangeText: t(loc, "ui.settings.wakeSleepValue", {
          wake: this.wakeDraft,
          sleep: this.sleepDraft,
        }),
        wakeId: "set-wake",
        sleepId: "set-sleep",
        wakeLabel: t(loc, "ui.settings.wakeTime"),
        sleepLabel: t(loc, "ui.settings.sleepTime"),
        wakeValue: this.wakeDraft,
        sleepValue: this.sleepDraft,
        open: this.wakeOpen,
        onToggle: () => {
          this.wakeOpen = !this.wakeOpen;
          this.render();
        },
        onDraftChange: (wake, sleep) => {
          this.wakeDraft = wake;
          this.sleepDraft = sleep;
        },
        onCommit: (w, s) => this.changePrefs({ wakeMin: w, sleepMin: s }),
      }),
      createSelectRow<Weekend["mode"]>({
        id: "set-weekend",
        label: t(loc, "ui.settings.weekend"),
        options: [
          { value: "same", label: t(loc, "ui.settings.weekendSame") },
          { value: "own", label: t(loc, "ui.settings.weekendOwn") },
          { value: "off", label: t(loc, "ui.settings.weekendOff") },
        ],
        selected: preferences.weekend.mode,
        onChange: (mode) => this.changePrefs(({ wakeMin, sleepMin }) => ({
          weekend: mode === "own" ? { mode, wakeMin, sleepMin } : { mode },
        })),
      }),
      preferences.weekend.mode === "own"
        ? createTimeRangeFields({
            wakeId: "set-weekend-wake",
            sleepId: "set-weekend-sleep",
            wakeLabel: t(loc, "ui.settings.weekendWakeTime"),
            sleepLabel: t(loc, "ui.settings.weekendSleepTime"),
            wakeValue: this.weekendDraft.wake,
            sleepValue: this.weekendDraft.sleep,
            onDraftChange: (wake, sleep) => {
              this.weekendDraft = { wake, sleep };
            },
            onCommit: (wakeMin, sleepMin) =>
              this.changePrefs({ weekend: { mode: "own", wakeMin, sleepMin } }),
          })
        : false,
      createSelectRow({
        id: "set-lang",
        label: t(loc, "ui.settings.language"),
        options: [
          { value: "system", label: t(loc, "ui.settings.langSystem") },
          { value: "pt-BR", label: t(loc, "ui.settings.langPtBr") },
          { value: "en", label: t(loc, "ui.settings.langEn") },
        ],
        selected: preferences.language,
        onChange: (language) => this.changePrefs({ language }),
      }),
      el("div", { className: "row row--segmented" }, [
        el("span", { className: "row__label", text: t(loc, "ui.settings.appearance") }),
        createSegmented({
          ariaLabel: t(loc, "ui.settings.appearance"),
          focusKey: "settings-theme",
          compact: true,
          selected: preferences.theme,
          items: [
            { value: "system", label: t(loc, "ui.settings.themeSystem") },
            { value: "light", label: t(loc, "ui.settings.themeLight") },
            { value: "dark", label: t(loc, "ui.settings.themeDark") },
          ],
          onSelect: (theme) => this.changePrefs({ theme }, `settings-theme-${theme}`),
        }),
      ]),
      el("div", { className: "row" }, [
        el("span", { className: "row__label", text: t(loc, "ui.settings.autostart") }),
        createSwitch(
          settings.autostart,
          t(loc, "ui.settings.autostart"),
          (enabled) =>
            this.runTask(async () => {
              const effective = await call("set_autostart", { enabled });
              if (!this.isAlive() || !this.settings) return;
              this.settings.autostart = effective;
            }),
          "settings-autostart",
          this.pending,
        ),
      ]),
      el("div", { className: "settings-updates" }, [
        el("div", { className: "row" }, [
          el("span", { className: "row__label", text: t(loc, "ui.settings.updates") }),
          createSwitch(preferences.checkUpdates, t(loc, "ui.settings.updates"),
            () => this.changePrefs((prefs) => ({ checkUpdates: !prefs.checkUpdates })),
            "settings-updates"),
        ]),
        el("p", { className: "note", text: t(loc, "ui.settings.updatesHint") }),
        el("p", { className: "note", text: t(loc, "ui.settings.aboutVersion", { version: settings.version }) }),
        createActionRow({
          label: t(loc, "ui.settings.checkNow"),
          focusKey: "check-now",
          chevron: false,
          onClick: () => {
            // A slow check has its own flag, so it never holds back a save.
            if (this.checking) return;
            this.checking = true;
            this.errorCode = null;
            this.render();
            this.runTask(async () => {
              try {
                this.checkResult = (await call("check_updates")) ? null : "current";
              } catch {
                this.checkResult = "failedCheck";
              } finally {
                this.checking = false;
              }
            });
          },
        }),
        this.checkResult && !snap?.availableUpdate
          ? el("p", { className: "note", attrs: { role: "status" },
              text: t(loc, "ui.settings." + this.checkResult) })
          : null,
        snap?.availableUpdate
          ? createActionRow({
              label: t(loc, "ui.settings.available", { version: snap.availableUpdate }),
              focusKey: "open-update",
              onClick: () => this.runTask(() => call("open_update")),
            })
          : null,
      ]),
      createActionRow({
        label: t(loc, "ui.settings.yourData"),
        focusKey: "nav-data",
        onClick: () => {
          this.screen = "data";
          this.errorCode = null;
          this.toast = null;
          this.render();
        },
      }),
    ]);

    // A native disabled button loses focus while the check runs.
    if (this.checking) rows.querySelector('[data-focus-key="check-now"]')?.setAttribute("aria-disabled", "true");

    if (!settings.tray) {
      rows.appendChild(
        createActionRow({
          label: t(loc, "ui.settings.quit"),
          focusKey: "settings-quit",
          chevron: false,
          disabled: this.pending,
          onClick: () => this.runTask(() => call("quit").then(() => undefined), { lock: true }),
        }),
      );
    }

    const body = el("div", { className: "panel-body" }, [
      this.errorBanner.el,
      el("h1", { className: "panel-title", text: t(loc, "ui.settings.title") }),
      el("div", { className: "gap-14" }),
      ...callouts,
      callouts.length > 0 ? el("div", { className: "gap-10" }) : false,
      el("p", { className: "panel-section-label", text: t(loc, "ui.settings.toneHeading") }),
      createSegmented({
        ariaLabel: t(loc, "ui.settings.toneGroup"),
        focusKey: "settings-tone",
        selected: String(preferences.initialLevel) as "1" | "2" | "3" | "4",
        items: [
          { value: "1", label: t(loc, "ui.settings.tone1") },
          { value: "2", label: t(loc, "ui.settings.tone2") },
          { value: "3", label: t(loc, "ui.settings.tone3") },
          { value: "4", label: t(loc, "ui.settings.tone4") },
        ],
        onSelect: (val) => this.changePrefs({ initialLevel: Number(val) as Level }, `settings-tone-${val}`),
      }),
      el("div", { className: "gap-8" }),
      el("p", { className: "note", text: t(loc, `ui.settings.tonePreview${preferences.initialLevel}`) }),
      el("div", { className: "gap-6" }),
      rows,
      this.toast
        ? el("p", {
            className: this.toast === this.shownToast ? "status-toast" : "status-toast panel-message-enter",
            text: this.toast,
          })
        : false,
      el("div", { className: "panel-spacer" }),
    ]);

    const footer = el("div", { className: "panel-footer" }, [
      el("button", {
        className: "btn btn--secondary btn--fill",
        text: t(loc, "ui.settings.testReminder"),
        attrs: { type: "button", disabled: this.pending || undefined },
        on: {
          click: () =>
            this.runTask(async () => {
              await call("test_notification");
              if (!this.isAlive()) return;
              this.toast = t(loc, "ui.settings.testSent");
              announce(this.toast);
            }),
        },
      }),
    ]);

    shell.append(body, footer);
  }

  private renderReminders(shell: HTMLElement, loc: Locale, settings: FullSettings): void {
    const { preferences, notifications } = settings;
    const breakNotify = breakKinds.some((kind) => preferences.breaks[kind].alert === "notify");
    const notify = breakNotify || preferences.waterAlert === "notify";
    const unavailable = notifications === "denied" || notifications === "unsupported";

    const rows = el("div", { className: "rows reminder-rows" });
    for (const kind of ["water", ...breakKinds] as const) {
      const setting = kind === "water" ? null : preferences.breaks[kind];
      const alert = setting?.alert ?? preferences.waterAlert;
      const name = t(loc, `ui.breaks.${kind}`);
      const label = name.charAt(0).toLocaleUpperCase(loc) + name.slice(1);
      const focusKey = `reminders-${kind}`;
      const segmented = createSegmented({
        ariaLabel: label,
        focusKey,
        selected: alert,
        items: (["off", "quiet", "notify"] as const).map((value) => ({
          value,
          label: t(loc, `ui.breaks.${value}`),
        })),
        onSelect: (next: Alert) => {
          this.changePrefs(
            ({ breaks }) => kind === "water"
              ? { waterAlert: next }
              : { breaks: { ...breaks, [kind]: { ...breaks[kind], alert: next } } },
            `${focusKey}-${next}`,
          );
        },
      });
      rows.append(el("div", { className: "row row--segmented reminder-goal" }, [
        el("span", { className: "row__label", text: label }),
        segmented,
      ]));

      if (kind === "water" || !setting || setting.alert === "off") continue;
      const interval = createSelectRow({
        id: `reminder-interval-${kind}`,
        label: t(loc, "ui.breaks.interval"),
        options: [20, 30, 45, 60, 90, 120].map((min) => ({
          value: String(min),
          label: t(loc, "ui.breaks.minutes", { min }),
        })),
        selected: String(setting.everyMin),
        onChange: (value) => this.changePrefs(({ breaks }) => ({
          breaks: { ...breaks, [kind]: { ...breaks[kind], everyMin: Number(value) } },
        })),
      });
      const select = interval.querySelector("select")!;
      select.setAttribute("aria-label", t(loc, "ui.breaks.intervalLabel", { name: label }));
      interval.append(el("button", {
        className: "btn btn--link reminder-try",
        text: t(loc, "ui.breaks.try"),
        attrs: {
          type: "button",
          "data-focus-key": `try-${kind}`,
          "aria-label": t(loc, "ui.breaks.tryLabel", { name: label }),
          disabled: this.pending || undefined,
        },
        on: { click: () => {
          this.toast = null;
          this.runTask(async () => {
            const notice = await call("test_break", { kind });
            if (!this.isAlive()) return;
            if (notice.status !== "accepted") throw "internal";
            this.toast = t(loc, "ui.settings.testSent");
            announce(this.toast);
          }, { lock: true });
        } },
      }));
      rows.append(interval);
    }

    rows.append(el("div", { className: "row" }, [
      el("span", { className: "row__label", text: t(loc, "ui.breaks.sound") }),
      createSwitch(
        preferences.breakSound,
        t(loc, "ui.breaks.sound"),
        () => this.changePrefs((prefs) => ({ breakSound: !prefs.breakSound })),
        "reminders-sound",
        // The eye countdown ends with a tone in Quiet too.
        !(breakNotify || preferences.breaks.eyes.alert === "quiet"),
      ),
    ]));

    shell.append(
      el("div", { className: "panel-body reminder-body" }, [
        this.errorBanner.el,
        el("h1", { className: "panel-title", text: t(loc, "ui.breaks.title") }),
        el("p", { className: "note", text: t(loc, "ui.breaks.quietNote") }),
        unavailable && notify ? el("div", { className: "callout" }, [
          el("p", { className: "callout__text", text: t(loc, "ui.breaks.permission") }),
        ]) : false,
        rows,
        this.toast ? el("p", { className: "status-toast", text: this.toast }) : false,
        el("p", { className: "note", text: t(loc, "ui.breaks.rules") }),
        el("p", { className: "note", text: t(loc, "ui.breaks.comfort") }),
      ]),
      el("div", { className: "panel-footer" }, [
        el("button", {
          className: "btn btn--secondary btn--fill",
          text: t(loc, "ui.onboarding.back"),
          attrs: { type: "button", disabled: this.pending || undefined },
          on: { click: () => {
            this.screen = "main";
            this.errorCode = null;
            this.toast = null;
            this.render();
            this.container.querySelector<HTMLButtonElement>('[data-focus-key="nav-reminders"]')?.focus();
          } },
        }),
      ]),
    );
  }

  private renderData(shell: HTMLElement, loc: Locale): void {
    const runExport = (format: "json" | "csv"): void => {
      this.runTask(
        async () => {
          const count = await call("export_data", { format });
          if (!this.isAlive()) return;
          this.toast = plural(loc, "ui.settings.exported", count);
          this.errorCode = null;
          announce(this.toast);
        },
        { ignoreCancelled: true },
      );
    };

    const body = el("div", { className: "panel-body" }, [
      this.errorBanner.el,
      el("div", { className: "panel-header-back" }, [
        el(
          "button",
          {
            className: "back-btn",
            attrs: { type: "button", "aria-label": t(loc, "ui.settings.back") },
            on: {
              click: () => {
                this.screen = "main";
                this.dismissPreview();
                this.errorCode = null;
                this.render();
              },
            },
          },
          [createIcon("chevLeft", 18, 2)],
        ),
        el("h1", { className: "panel-title", text: t(loc, "ui.settings.dataTitle") }),
      ]),
      el("p", { className: "panel-sub", text: t(loc, "ui.settings.dataLead") }),
      el("div", { className: "gap-10" }),
      el("div", { className: "rows" }, [
        createActionRow({
          label: t(loc, "ui.settings.backupNow"),
          onClick: () =>
            this.runTask(async () => {
              await call("backup_now");
              if (!this.isAlive()) return;
              this.toast = t(loc, "ui.settings.backupDone");
              this.errorCode = null;
              announce(this.toast);
            }),
        }),
        createActionRow({ label: t(loc, "ui.settings.exportJson"), onClick: () => runExport("json") }),
        createActionRow({ label: t(loc, "ui.settings.exportCsv"), onClick: () => runExport("csv") }),
        createActionRow({
          label: t(loc, "ui.settings.restoreJson"),
          onClick: () =>
            this.runTask(
              async () => {
                const generation = ++this.previewGeneration;
                const preview = await call("preview_import");
                if (!this.isAlive() || generation !== this.previewGeneration) {
                  await call("discard_import", { token: preview.token });
                  return;
                }
                this.importPreview = preview;
                this.errorCode = null;
              },
              { ignoreCancelled: true },
            ),
        }),
      ]),
      this.importPreview
        ? el("div", {
            className: this.importPreview === this.shownImportPreview ? "callout" : "callout panel-message-enter",
          }, [
            el("p", { className: "callout__title", text: t(loc, "ui.settings.restoreConfirmTitle") }),
            el("p", {
              className: "callout__text",
              text: plural(loc, "ui.settings.restoreConfirmBody", this.importPreview.entries, {
                version: this.importPreview.schemaVersion,
              }),
            }),
            el("div", { className: "actions-row" }, [
              el("button", {
                className: "btn btn--secondary",
                text: t(loc, "ui.settings.cancel"),
                attrs: { type: "button" },
                on: {
                  click: () => {
                    this.dismissPreview();
                    this.render();
                  },
                },
              }),
              el("button", {
                className: "btn btn--primary",
                text: t(loc, "ui.settings.restoreApply"),
                attrs: {
                  type: "button",
                  "data-focus-key": "restore-apply",
                  "aria-disabled": this.pending ? "true" : undefined,
                },
                on: {
                  click: () => {
                    const token = this.importPreview!.token;
                    this.runTask(async () => {
                      const startGen = this.store.generation;
                      const snap = await call("apply_import", { token });
                      if (!this.isAlive()) return;
                      // The data is replaced: retire the token and the old settings before the next read can fail.
                      if (this.importPreview?.token === token) this.importPreview = null;
                      this.glassDraft = null;
                      this.store.applyMutationResult(snap, startGen);
                      this.render();
                      this.settings = null;
                      this.toast = t(loc, "ui.settings.restoreDone");
                      announce(this.toast);
                      const updated = await call("get_settings");
                      if (!this.isAlive()) return;
                      this.settings = updated;
                      this.resetHourDrafts(updated.preferences);
                    }, { lock: true });
                  },
                },
              }),
            ]),
          ])
        : false,
      this.toast
        ? el("p", {
            className: this.toast === this.shownToast ? "status-toast" : "status-toast panel-message-enter",
            text: this.toast,
          })
        : false,
      el("div", { className: "gap-12" }),
      el("p", { className: "note", text: t(loc, "ui.settings.encryptionNote") }),
      el("div", { className: "gap-10" }),
      el("p", { className: "note", text: t(loc, "ui.settings.webviewNote") }),
      el("div", { className: "panel-spacer" }),
      el("div", { className: "about-block" }, [
        el("p", { className: "note", text: t(loc, "ui.settings.aboutHealth") }),
      ]),
    ]);

    const footer = el("div", { className: "panel-footer" }, [
      el("button", {
        className: "btn btn--danger-soft btn--fill",
        text: t(loc, "ui.settings.eraseAllBtn"),
        attrs: { type: "button" },
        on: {
          click: () => {
            this.dismissPreview();
            this.screen = "erase";
            this.errorCode = null;
            this.render();
          },
        },
      }),
    ]);

    shell.append(body, footer);
  }

  private renderErase(shell: HTMLElement, loc: Locale): void {
    const body = el("div", { className: "panel-body" }, [
      this.errorBanner.el,
      el("h1", { className: "panel-title", text: t(loc, "ui.settings.eraseTitle") }),
      el("div", { className: "gap-8" }),
      el("p", { className: "note note--body", text: t(loc, "ui.settings.eraseBody") }),
      el("div", { className: "panel-spacer" }),
    ]);

    const footer = el("div", { className: "panel-footer" }, [
      el("button", {
        className: "btn btn--danger-solid btn--fill",
        text: t(loc, "ui.settings.eraseConfirmBtn"),
        attrs: { type: "button", disabled: this.pending || undefined },
        on: {
          click: () =>
            this.runTask(
              async () => {
                const startGen = this.store.generation;
                const snap = await call("erase_all", { confirmed: true });
                if (!this.isAlive()) return;
                // Erasing opens the setup panel by itself.
                this.store.applyMutationResult(snap, startGen);
              },
              { lock: true },
            ),
        },
      }),
      el("button", {
        className: "btn btn--secondary btn--fill",
        text: t(loc, "ui.settings.cancel"),
        attrs: { type: "button", disabled: this.pending || undefined },
        on: {
          click: () => {
            this.screen = "data";
            this.errorCode = null;
            this.render();
          },
        },
      }),
    ]);

    shell.append(body, footer);
  }
}
