import { call } from "../shared/api";
import type {
  ErrorCode,
  Evaluation,
  FullSettings,
  GoalInput,
  ImportPreview,
  Level,
  Locale,
  PauseFor,
  Preferences,
  Profile,
} from "../shared/contract";
import {
  announce,
  append,
  clear,
  createSegmented,
  createSwitch,
  el,
} from "../shared/dom";
import { createIcon } from "../shared/icons";
import {
  errorText,
  formatMinutes,
  formatNumber,
  formatTime,
  parseTimeInput,
  plural,
  t,
  toErrorCode,
} from "../shared/i18n";
import type { SnapshotStore } from "../shared/store";

type SettingsScreen = "main" | "goal" | "data" | "erase";

export class SettingsView {
  private readonly container: HTMLElement;
  private readonly store: SnapshotStore;
  private screen: SettingsScreen = "main";
  private settings: FullSettings | null = null;
  private draftProfile: Profile | null = null;
  private draftGoalMode: "calc" | "manual" = "calc";
  private draftManualMl = "2000";
  private draftFoodMl: number | null = null;
  private draftDrinksMl = 0;
  private draftEval: Evaluation | null = null;
  private wakeOpen = false;
  private bodyOpen = false;
  private importPreview: ImportPreview | null = null;
  private errorCode: ErrorCode | null = null;
  private toast: string | null = null;
  private pending = false;

  constructor(container: HTMLElement, store: SnapshotStore) {
    this.container = container;
    this.store = store;
  }

  private get locale(): Locale {
    return this.store.snapshot?.locale ?? "pt-BR";
  }

  async mount(): Promise<void> {
    try {
      this.settings = await call("get_settings");
      this.resetDraftFromSettings();
      if (import.meta.env.DEV || import.meta.env.MODE === "mock") {
        const s = new URLSearchParams(window.location.search).get("screen");
        if (s === "goal" || s === "data" || s === "erase" || s === "main") {
          this.screen = s;
        }
      }
    } catch (err) {
      this.errorCode = toErrorCode(err);
    }
    this.render();
  }

  private resetDraftFromSettings(): void {
    if (!this.settings) return;
    this.draftProfile = { ...this.settings.profile };
    this.draftGoalMode = this.settings.goal?.method === "manual" ? "manual" : "calc";
    this.draftManualMl = String(this.settings.goal?.pureMl ?? "");
    this.draftFoodMl = this.settings.goal?.foodMl ?? this.settings.evaluation.foodMl;
    this.draftDrinksMl = this.settings.goal?.drinksMl ?? this.settings.evaluation.drinksMl ?? 0;
    this.draftEval = this.settings.evaluation;
  }

  private isPassiveDraft(): boolean {
    const p = this.draftProfile;
    if (!p) return false;
    return p.screening === "yes" || p.screening === "unsure" || (p.age !== null && p.age < 18);
  }

  private async savePrefs(next: Preferences): Promise<void> {
    if (this.pending || !this.settings) return;
    this.pending = true;
    this.errorCode = null;
    const startGen = this.store.generation;
    try {
      const snap = await call("save_preferences", { preferences: next });
      this.store.applyMutationResult(snap, startGen);
      this.settings = await call("get_settings");
      this.toast = t(this.locale, "ui.settings.saved");
      announce(this.toast);
    } catch (err) {
      this.errorCode = toErrorCode(err);
    } finally {
      this.pending = false;
      this.render();
    }
  }

  private async refreshDraftEval(): Promise<void> {
    if (!this.draftProfile) return;
    try {
      this.draftEval = await call("evaluate_profile", {
        profile: this.draftProfile,
        foodMl: this.draftFoodMl,
        drinksMl: this.draftDrinksMl,
      });
    } catch (err) {
      this.errorCode = toErrorCode(err);
    }
    this.render();
  }

  private async saveGoalProfile(): Promise<void> {
    if (!this.draftProfile || this.pending) return;
    let goal: GoalInput;
    if (this.isPassiveDraft()) {
      goal = { method: "off" };
    } else if (this.draftGoalMode === "calc" && this.draftEval?.pureMl) {
      goal = {
        method: "efsa2010-v1",
        foodMl: this.draftFoodMl ?? this.draftEval.foodMl ?? 0,
        drinksMl: this.draftDrinksMl,
      };
    } else {
      const trimmed = this.draftManualMl.trim();
      if (trimmed === "") {
        goal = { method: "off" };
      } else {
        const parsed = Math.round(Number(trimmed));
        if (!Number.isFinite(parsed) || parsed < 1 || parsed > 10_000) {
          this.errorCode = "invalidInput";
          this.render();
          return;
        }
        goal = { method: "manual", pureMl: parsed };
      }
    }

    this.pending = true;
    this.errorCode = null;
    const startGen = this.store.generation;
    try {
      const snap = await call("save_profile", { profile: this.draftProfile, goal });
      this.store.applyMutationResult(snap, startGen);
      this.settings = await call("get_settings");
      this.resetDraftFromSettings();
      this.screen = "main";
      this.toast = t(this.locale, "ui.settings.saved");
      announce(this.toast);
    } catch (err) {
      this.errorCode = toErrorCode(err);
    } finally {
      this.pending = false;
      this.render();
    }
  }

  private renderError(): HTMLElement | null {
    if (!this.errorCode) return null;
    const text = errorText(this.locale, this.errorCode);
    if (!text) return null;
    return el("p", { className: "panel-error-box", text, attrs: { role: "alert" } });
  }

  render(): void {
    const loc = this.locale;
    clear(this.container);
    const shell = el("main", { className: "panel-shell" });

    if (!this.settings) {
      append(shell, this.renderError());
      this.container.appendChild(shell);
      return;
    }

    if (this.screen === "main") this.renderMain(shell, loc, this.settings);
    else if (this.screen === "goal") this.renderGoal(shell, loc, this.settings);
    else if (this.screen === "data") this.renderData(shell, loc, this.settings);
    else this.renderErase(shell, loc);

    this.container.appendChild(shell);
  }

  private makeSelect<T extends string>(
    id: string,
    ariaLabel: string,
    options: { value: T; label: string }[],
    selected: T,
    onChange: (value: T) => void,
  ): HTMLSelectElement {
    const select = el("select", {
      className: "row-select",
      attrs: { id, "aria-label": ariaLabel },
      on: { change: () => onChange(select.value as T) },
    });
    for (const opt of options) {
      const option = el("option", { text: opt.label, attrs: { value: opt.value } });
      option.selected = opt.value === selected;
      select.appendChild(option);
    }
    return select;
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
                  attrs: { type: "button", disabled: this.pending || undefined },
                  on: {
                    click: () => {
                      void call("request_notifications").then(async () => {
                        this.settings = await call("get_settings");
                        this.render();
                      });
                    },
                  },
                })
              : false,
          ]),
          el("p", { className: "callout__text", text: t(loc, messageKey) }),
        ]),
      );
    }

    const pauseOptions: { value: PauseFor; label: string }[] = [
      { value: "off", label: snap?.paused
          ? snap.paused.untilMs !== null
            ? t(loc, "ui.settings.pauseUntil", { time: formatTime(loc, snap.paused.untilMs) })
            : t(loc, "ui.settings.pauseForever")
          : t(loc, "ui.settings.pauseOff") },
      { value: "1h", label: t(loc, "ui.settings.pause1h") },
      { value: "2h", label: t(loc, "ui.settings.pause2h") },
      { value: "tomorrow", label: t(loc, "ui.settings.pauseTomorrow") },
      { value: "forever", label: t(loc, "ui.settings.pauseForever") },
    ];
    if (snap?.paused) {
      pauseOptions[0] = { value: "off", label: t(loc, "ui.settings.pauseOff") };
    }
    const currentPause: PauseFor = snap?.paused
      ? snap.paused.untilMs === null
        ? "forever"
        : "tomorrow"
      : "off";

    const goalSummary =
      settings.goal?.pureMl !== null && settings.goal?.pureMl !== undefined
        ? t(loc, "ui.settings.goalValueMl", { ml: formatNumber(loc, settings.goal.pureMl) })
        : t(loc, "ui.settings.goalValueOff");

    const wakeRow = el(
      "button",
      {
        className: "row row--button",
        attrs: { type: "button", "aria-expanded": String(this.wakeOpen) },
        on: {
          click: () => {
            this.wakeOpen = !this.wakeOpen;
            this.render();
          },
        },
      },
      [
        el("span", { className: "row__label", text: t(loc, "ui.settings.wakeSleep") }),
        el("span", { className: "row__value" }, [
          t(loc, "ui.settings.wakeSleepValue", {
            wake: formatMinutes(preferences.wakeMin),
            sleep: formatMinutes(preferences.sleepMin),
          }),
          createIcon("chev", 14, 2),
        ]),
      ],
    );

    const rows = el("div", { className: "rows" }, [
      el("div", { className: "row" }, [
        el("span", { className: "row__label", text: t(loc, "ui.settings.sound") }),
        createSwitch(preferences.sound, t(loc, "ui.settings.sound"), (next) => {
          void this.savePrefs({ ...preferences, sound: next });
        }, this.pending),
      ]),
      el("div", { className: "row" }, [
        el("label", { className: "row__label", text: t(loc, "ui.settings.pause"), attrs: { for: "set-pause" } }),
        el("span", { className: "row-inline-value" }, [
          this.makeSelect(
            "set-pause",
            t(loc, "ui.settings.pause"),
            pauseOptions,
            currentPause,
            (duration) => {
              const startGen = this.store.generation;
              void call("pause", { duration })
                .then((nextSnap) => {
                  this.store.applyMutationResult(nextSnap, startGen);
                  this.errorCode = null;
                  this.render();
                })
                .catch((err) => {
                  this.errorCode = toErrorCode(err);
                  this.render();
                });
            },
          ),
          createIcon("chev", 14, 2),
        ]),
      ]),
      el("div", { className: "row" }, [
        el("label", { className: "row__label", text: t(loc, "ui.settings.snoozeFor"), attrs: { for: "set-snooze" } }),
        el("span", { className: "row-inline-value" }, [
          this.makeSelect(
            "set-snooze",
            t(loc, "ui.settings.snoozeFor"),
            [10, 15, 20, 30].map((m) => ({
              value: String(m),
              label: t(loc, "ui.settings.snoozeOption", { min: m }),
            })),
            String(preferences.snoozeMin),
            (val) => void this.savePrefs({ ...preferences, snoozeMin: Number(val) }),
          ),
          createIcon("chev", 14, 2),
        ]),
      ]),
      el("div", { className: "row" }, [
        el("label", { className: "row__label", text: t(loc, "ui.settings.quickGlass"), attrs: { for: "set-quick" } }),
        el("span", { className: "row-inline-value" }, [
          this.makeSelect(
            "set-quick",
            t(loc, "ui.settings.quickGlass"),
            [150, 250, 350, 500, 750, 1000].map((ml) => ({
              value: String(ml),
              label: t(loc, "ui.settings.quickOption", { ml: formatNumber(loc, ml) }),
            })),
            String(preferences.quickMl),
            (val) => void this.savePrefs({ ...preferences, quickMl: Number(val) }),
          ),
          createIcon("chev", 14, 2),
        ]),
      ]),
      el(
        "button",
        {
          className: "row row--button",
          attrs: { type: "button" },
          on: {
            click: () => {
              this.resetDraftFromSettings();
              this.screen = "goal";
              this.errorCode = null;
              this.toast = null;
              this.render();
            },
          },
        },
        [
          el("span", { className: "row__label", text: t(loc, "ui.settings.goalAndProfile") }),
          el("span", { className: "row__value" }, [goalSummary, createIcon("chev", 14, 2)]),
        ],
      ),
      wakeRow,
    ]);

    if (this.wakeOpen) {
      const wakeInput = el("input", {
        className: "time-input",
        attrs: { id: "set-wake", type: "time", value: formatMinutes(preferences.wakeMin) },
      });
      wakeInput.value = formatMinutes(preferences.wakeMin);
      const sleepInput = el("input", {
        className: "time-input",
        attrs: { id: "set-sleep", type: "time", value: formatMinutes(preferences.sleepMin) },
      });
      sleepInput.value = formatMinutes(preferences.sleepMin);
      const commit = (): void => {
        const w = parseTimeInput(wakeInput.value);
        const s = parseTimeInput(sleepInput.value);
        if (w !== null && s !== null && w !== s) {
          void this.savePrefs({ ...preferences, wakeMin: w, sleepMin: s });
        }
      };
      wakeInput.addEventListener("change", commit);
      sleepInput.addEventListener("change", commit);

      rows.appendChild(
        el("div", { className: "row-expand" }, [
          el("div", { className: "row-expand__item" }, [
            el("label", { className: "row-expand__label", text: t(loc, "ui.settings.wakeTime"), attrs: { for: "set-wake" } }),
            wakeInput,
          ]),
          el("div", { className: "row-expand__item" }, [
            el("label", { className: "row-expand__label", text: t(loc, "ui.settings.sleepTime"), attrs: { for: "set-sleep" } }),
            sleepInput,
          ]),
        ]),
      );
    }

    rows.append(
      el("div", { className: "row" }, [
        el("label", { className: "row__label", text: t(loc, "ui.settings.language"), attrs: { for: "set-lang" } }),
        el("span", { className: "row-inline-value" }, [
          this.makeSelect(
            "set-lang",
            t(loc, "ui.settings.language"),
            [
              { value: "system", label: t(loc, "ui.settings.langSystem") },
              { value: "pt-BR", label: t(loc, "ui.settings.langPtBr") },
              { value: "en", label: t(loc, "ui.settings.langEn") },
            ],
            preferences.language,
            (language) => void this.savePrefs({ ...preferences, language }),
          ),
          createIcon("chev", 14, 2),
        ]),
      ]),
      el("div", { className: "row" }, [
        el("span", { className: "row__label", text: t(loc, "ui.settings.autostart") }),
        createSwitch(settings.autostart, t(loc, "ui.settings.autostart"), (enabled) => {
          void call("set_autostart", { enabled })
            .then((effective) => {
              if (this.settings) this.settings.autostart = effective;
              this.render();
            })
            .catch((err) => {
              this.errorCode = toErrorCode(err);
              this.render();
            });
        }, this.pending),
      ]),
      el(
        "button",
        {
          className: "row row--button",
          attrs: { type: "button" },
          on: {
            click: () => {
              this.screen = "data";
              this.importPreview = null;
              this.errorCode = null;
              this.toast = null;
              this.render();
            },
          },
        },
        [
          el("span", { className: "row__label", text: t(loc, "ui.settings.yourData") }),
          el("span", { className: "row__value" }, [createIcon("chev", 14, 2)]),
        ],
      ),
    );

    const body = el("div", { className: "panel-body" }, [
      this.renderError() ?? false,
      el("h1", { className: "panel-title", text: t(loc, "ui.settings.title") }),
      el("div", { className: "gap-14" }),
      ...callouts,
      callouts.length > 0 ? el("div", { className: "gap-10" }) : false,
      el("p", { className: "panel-section-label", text: t(loc, "ui.settings.toneHeading") }),
      createSegmented({
        ariaLabel: t(loc, "ui.settings.toneGroup"),
        selected: String(preferences.initialLevel) as "1" | "2" | "3" | "4",
        items: [
          { value: "1", label: t(loc, "ui.settings.tone1") },
          { value: "2", label: t(loc, "ui.settings.tone2") },
          { value: "3", label: t(loc, "ui.settings.tone3") },
          { value: "4", label: t(loc, "ui.settings.tone4") },
        ],
        onSelect: (val) => {
          void this.savePrefs({ ...preferences, initialLevel: Number(val) as Level });
        },
      }),
      el("div", { className: "gap-8" }),
      el("p", { className: "note", text: t(loc, `ui.settings.tonePreview${preferences.initialLevel}`) }),
      el("div", { className: "gap-6" }),
      rows,
      this.toast ? el("p", { className: "status-toast", text: this.toast }) : false,
      el("div", { className: "panel-spacer" }),
    ]);

    const footer = el("div", { className: "panel-footer" }, [
      el("button", {
        className: "btn btn--secondary btn--fill",
        text: t(loc, "ui.settings.testReminder"),
        attrs: { type: "button", disabled: this.pending || undefined },
        on: {
          click: () => {
            void call("test_notification")
              .then(() => {
                this.toast = t(loc, "ui.settings.testSent");
                announce(this.toast);
                this.render();
              })
              .catch((err) => {
                this.errorCode = toErrorCode(err);
                this.render();
              });
          },
        },
      }),
    ]);

    shell.append(body, footer);
  }

  private renderGoal(shell: HTMLElement, loc: Locale, _settings: FullSettings): void {
    const profile = this.draftProfile!;
    const passive = this.isPassiveDraft();

    const body = el("div", { className: "panel-body" }, [
      this.renderError() ?? false,
      el("h1", { className: "panel-title", text: t(loc, "ui.settings.goalTitle") }),
      el("div", { className: "gap-14" }),
    ]);

    if (passive) {
      body.append(
        el("div", { className: "callout" }, [
          el("p", { className: "callout__text", text: t(loc, "ui.settings.passiveNotice") }),
        ]),
        el("div", { className: "gap-12" }),
      );
      const profInput = el("input", {
        className: "field__input",
        attrs: {
          id: "set-prof-ml",
          type: "number",
          inputmode: "numeric",
          min: "1",
          max: "10000",
          placeholder: "—",
          value: profile.professionalMl !== null ? String(profile.professionalMl) : "",
        },
        on: {
          input: () => {
            const trimmed = profInput.value.trim();
            profile.professionalMl = trimmed === "" ? null : Math.round(Number(trimmed));
          },
        },
      });
      profInput.value = profile.professionalMl !== null ? String(profile.professionalMl) : "";
      body.append(
        el("label", { className: "panel-section-label", text: t(loc, "ui.settings.professionalNote"), attrs: { for: "set-prof-ml" } }),
        el("div", { className: "field" }, [
          profInput,
          el("span", { className: "field__unit", text: t(loc, "ui.settings.professionalUnit") }),
        ]),
        el("div", { className: "gap-6" }),
        el("p", { className: "note", text: t(loc, "ui.settings.professionalHint") }),
        el("div", { className: "gap-12" }),
      );
    } else {
      body.append(
        createSegmented({
          ariaLabel: t(loc, "ui.settings.goalModeLabel"),
          selected: this.draftGoalMode,
          items: [
            { value: "calc", label: t(loc, "ui.settings.calcTab") },
            { value: "manual", label: t(loc, "ui.settings.manualTab") },
          ],
          onSelect: (mode) => {
            this.draftGoalMode = mode;
            if (mode === "calc") void this.refreshDraftEval();
            else this.render();
          },
        }),
        el("div", { className: "gap-14" }),
      );

      if (this.draftGoalMode === "calc") {
        const numText =
          this.draftEval?.pureMl !== null && this.draftEval?.pureMl !== undefined
            ? formatNumber(loc, this.draftEval.pureMl)
            : "—";
        append(
          body,
          el("div", { className: "goal-display" }, [
            el("span", { className: "goal-display__num", text: numText }),
            el("span", { className: "goal-display__unit", text: t(loc, "ui.settings.mlPerDay") }),
          ]),
          this.draftEval?.totalMl !== null &&
            this.draftEval?.totalMl !== undefined &&
            this.draftEval?.foodMl !== null &&
            this.draftEval?.foodMl !== undefined
            ? el("p", {
                className: "note",
                text: t(loc, "ui.settings.efsaEstimateLabel", {
                  total: formatNumber(loc, this.draftEval.totalMl),
                  food: formatNumber(loc, this.draftFoodMl ?? this.draftEval.foodMl),
                  drinks:
                    this.draftDrinksMl > 0
                      ? `−${formatNumber(loc, this.draftDrinksMl)} ml`
                      : "0 ml",
                }),
              })
            : false,
          el("div", { className: "gap-8" }),
        );
      } else {
        const manualInput = el("input", {
          className: "field__input",
          attrs: {
            id: "set-manual-ml",
            type: "number",
            inputmode: "numeric",
            min: "1",
            max: "10000",
            placeholder: t(loc, "ui.settings.manualNoGoal"),
            value: this.draftManualMl,
            "aria-label": t(loc, "ui.settings.manualGoalLabel"),
          },
          on: {
            input: () => {
              this.draftManualMl = manualInput.value;
            },
          },
        });
        manualInput.value = this.draftManualMl;
        body.append(
          el("div", { className: "field" }, [
            manualInput,
            el("span", { className: "field__unit", text: t(loc, "ui.settings.mlPerDay") }),
          ]),
          el("div", { className: "gap-8" }),
        );
      }
    }

    const ageInput = el("input", {
      className: "row-number",
      attrs: {
        id: "set-age",
        type: "number",
        inputmode: "numeric",
        min: "1",
        max: "120",
        placeholder: t(loc, "ui.settings.ageOptional"),
        value: profile.age !== null ? String(profile.age) : "",
      },
      on: {
        change: () => {
          const trimmed = ageInput.value.trim();
          profile.age = trimmed === "" ? null : Math.round(Number(trimmed));
          void this.refreshDraftEval();
        },
      },
    });
    ageInput.value = profile.age !== null ? String(profile.age) : "";

    const rows = el("div", { className: "rows" }, [
      el("div", { className: "row" }, [
        el("label", { className: "row__label", text: t(loc, "ui.settings.age"), attrs: { for: "set-age" } }),
        el("span", { className: "row-inline-edit" }, [
          ageInput,
          profile.age !== null
            ? el("span", {
                className: "muted",
                text: plural(loc, "ui.settings.ageValue", profile.age).replace(/^\d+\s*/, ""),
              })
            : false,
        ]),
      ]),
      el("div", { className: "row" }, [
        el("label", { className: "row__label", text: t(loc, "ui.settings.referenceSex"), attrs: { for: "set-sex" } }),
        el("span", { className: "row-inline-value" }, [
          this.makeSelect(
            "set-sex",
            t(loc, "ui.settings.referenceSex"),
            [
              { value: "skip", label: t(loc, "ui.settings.sexSkip") },
              { value: "f", label: t(loc, "ui.settings.sexFemale") },
              { value: "m", label: t(loc, "ui.settings.sexMale") },
            ],
            profile.sex ?? "skip",
            (val) => {
              profile.sex = val === "skip" ? null : val;
              void this.refreshDraftEval();
            },
          ),
          createIcon("chev", 14, 2),
        ]),
      ]),
      el("div", { className: "row" }, [
        el("label", { className: "row__label", text: t(loc, "ui.settings.otherDrinks"), attrs: { for: "set-drinks" } }),
        el("span", { className: "row-inline-value" }, [
          this.makeSelect(
            "set-drinks",
            t(loc, "ui.settings.otherDrinks"),
            [
              { value: "0", label: t(loc, "ui.settings.drinksNone") },
              { value: "300", label: t(loc, "ui.settings.drinksModerate") },
              { value: "600", label: t(loc, "ui.settings.drinksHigh") },
            ],
            this.draftDrinksMl >= 600 ? "600" : this.draftDrinksMl >= 300 ? "300" : "0",
            (val) => {
              this.draftDrinksMl = Number(val);
              void this.refreshDraftEval();
            },
          ),
          createIcon("chev", 14, 2),
        ]),
      ]),
      el("div", { className: "row" }, [
        el("label", { className: "row__label", text: t(loc, "ui.settings.activity"), attrs: { for: "set-activity" } }),
        el("span", { className: "row-inline-value" }, [
          this.makeSelect(
            "set-activity",
            t(loc, "ui.settings.activity"),
            [
              { value: "low", label: t(loc, "ui.settings.actLow") },
              { value: "moderate", label: t(loc, "ui.settings.actModerate") },
              { value: "high", label: t(loc, "ui.settings.actHigh") },
              { value: "unknown", label: t(loc, "ui.settings.actUnknown") },
            ],
            profile.activity,
            (val) => {
              profile.activity = val;
              void this.refreshDraftEval();
            },
          ),
          createIcon("chev", 14, 2),
        ]),
      ]),
      el("div", { className: "row" }, [
        el("label", { className: "row__label", text: t(loc, "ui.settings.heat"), attrs: { for: "set-heat" } }),
        el("span", { className: "row-inline-value" }, [
          this.makeSelect(
            "set-heat",
            t(loc, "ui.settings.heat"),
            [
              { value: "moderate", label: t(loc, "ui.settings.heatModerate") },
              { value: "hot", label: t(loc, "ui.settings.heatHot") },
              { value: "cold", label: t(loc, "ui.settings.heatCold") },
              { value: "unknown", label: t(loc, "ui.settings.heatUnknown") },
            ],
            profile.heat,
            (val) => {
              profile.heat = val;
              void this.refreshDraftEval();
            },
          ),
          createIcon("chev", 14, 2),
        ]),
      ]),
      el(
        "button",
        {
          className: "row row--button",
          attrs: { type: "button", "aria-expanded": String(this.bodyOpen) },
          on: {
            click: () => {
              this.bodyOpen = !this.bodyOpen;
              this.render();
            },
          },
        },
        [
          el("span", { className: "row__label", text: t(loc, "ui.settings.weightHeight") }),
          el("span", { className: "row__value" }, [
            profile.weightG && profile.heightMm
              ? `${Math.round(profile.weightG / 1000)} kg · ${Math.round(profile.heightMm / 10)} cm`
              : t(loc, "ui.settings.optional"),
            createIcon("chev", 14, 2),
          ]),
        ],
      ),
    ]);

    if (this.bodyOpen) {
      const weightInput = el("input", {
        className: "time-input",
        attrs: {
          id: "set-weight",
          type: "number",
          min: "20",
          max: "400",
          placeholder: "kg",
          value: profile.weightG !== null ? String(Math.round(profile.weightG / 1000)) : "",
        },
        on: {
          change: () => {
            const trimmed = weightInput.value.trim();
            profile.weightG = trimmed === "" ? null : Math.round(Number(trimmed) * 1000);
          },
        },
      });
      weightInput.value = profile.weightG !== null ? String(Math.round(profile.weightG / 1000)) : "";

      const heightInput = el("input", {
        className: "time-input",
        attrs: {
          id: "set-height",
          type: "number",
          min: "50",
          max: "260",
          placeholder: "cm",
          value: profile.heightMm !== null ? String(Math.round(profile.heightMm / 10)) : "",
        },
        on: {
          change: () => {
            const trimmed = heightInput.value.trim();
            profile.heightMm = trimmed === "" ? null : Math.round(Number(trimmed) * 10);
          },
        },
      });
      heightInput.value = profile.heightMm !== null ? String(Math.round(profile.heightMm / 10)) : "";

      rows.appendChild(
        el("div", { className: "row-expand" }, [
          el("div", { className: "row-expand__item" }, [
            el("label", { className: "row-expand__label", text: t(loc, "ui.settings.weightKg"), attrs: { for: "set-weight" } }),
            weightInput,
          ]),
          el("div", { className: "row-expand__item" }, [
            el("label", { className: "row-expand__label", text: t(loc, "ui.settings.heightCm"), attrs: { for: "set-height" } }),
            heightInput,
          ]),
        ]),
      );
    }

    rows.appendChild(
      el("div", { className: "row" }, [
        el("label", { className: "row__label", text: t(loc, "ui.settings.health"), attrs: { for: "set-health" } }),
        el("span", { className: "row-inline-value" }, [
          this.makeSelect(
            "set-health",
            t(loc, "ui.settings.health"),
            [
              { value: "no", label: t(loc, "ui.settings.healthNone") },
              { value: "yes", label: t(loc, "ui.settings.healthYes") },
              { value: "unsure", label: t(loc, "ui.settings.healthUnsure") },
            ],
            profile.screening ?? "unsure",
            (val) => {
              profile.screening = val;
              void this.refreshDraftEval();
            },
          ),
          createIcon("chev", 14, 2),
        ]),
      ]),
    );

    append(
      body,
      rows,
      el("div", { className: "gap-8" }),
      el("p", { className: "note", text: t(loc, "ui.settings.weightHeightNote") }),
      profile.age !== null && profile.age >= 65
        ? el("p", { className: "note", text: t(loc, "ui.settings.seniorNote") })
        : false,
      el("div", { className: "panel-spacer" }),
    );

    const footer = el("div", { className: "panel-footer" }, [
      el("div", { className: "actions-row" }, [
        el("button", {
          className: "btn btn--secondary",
          text: t(loc, "ui.settings.cancel"),
          attrs: { type: "button", disabled: this.pending || undefined },
          on: {
            click: () => {
              this.resetDraftFromSettings();
              this.screen = "main";
              this.errorCode = null;
              this.render();
            },
          },
        }),
        el("button", {
          className: "btn btn--primary",
          text: t(loc, "ui.settings.save"),
          attrs: { type: "button", disabled: this.pending || undefined },
          on: { click: () => void this.saveGoalProfile() },
        }),
      ]),
    ]);

    shell.append(body, footer);
  }

  private renderData(shell: HTMLElement, loc: Locale, settings: FullSettings): void {
    const runExport = (format: "json" | "csv"): void => {
      void call("export_data", { format })
        .then((count) => {
          this.toast = plural(loc, "ui.settings.exported", count);
          this.errorCode = null;
          announce(this.toast);
          this.render();
        })
        .catch((err) => {
          const code = toErrorCode(err);
          if (code !== "cancelled") this.errorCode = code;
          this.render();
        });
    };

    const body = el("div", { className: "panel-body" }, [
      this.renderError() ?? false,
      el("div", { className: "panel-header-back" }, [
        el(
          "button",
          {
            className: "back-btn",
            attrs: { type: "button", "aria-label": t(loc, "ui.settings.back") },
            on: {
              click: () => {
                this.screen = "main";
                this.importPreview = null;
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
        el(
          "button",
          {
            className: "row row--button",
            attrs: { type: "button" },
            on: {
              click: () => {
                void call("backup_now")
                  .then(() => {
                    this.toast = t(loc, "ui.settings.backupDone");
                    this.errorCode = null;
                    announce(this.toast);
                    this.render();
                  })
                  .catch((err) => {
                    this.errorCode = toErrorCode(err);
                    this.render();
                  });
              },
            },
          },
          [
            el("span", { className: "row__label", text: t(loc, "ui.settings.backupNow") }),
            el("span", { className: "row__value" }, [createIcon("chev", 14, 2)]),
          ],
        ),
        el(
          "button",
          {
            className: "row row--button",
            attrs: { type: "button" },
            on: { click: () => runExport("json") },
          },
          [
            el("span", { className: "row__label", text: t(loc, "ui.settings.exportJson") }),
            el("span", { className: "row__value" }, [createIcon("chev", 14, 2)]),
          ],
        ),
        el(
          "button",
          {
            className: "row row--button",
            attrs: { type: "button" },
            on: { click: () => runExport("csv") },
          },
          [
            el("span", { className: "row__label", text: t(loc, "ui.settings.exportCsv") }),
            el("span", { className: "row__value" }, [createIcon("chev", 14, 2)]),
          ],
        ),
        el(
          "button",
          {
            className: "row row--button",
            attrs: { type: "button" },
            on: {
              click: () => {
                void call("preview_import")
                  .then((preview) => {
                    this.importPreview = preview;
                    this.errorCode = null;
                    this.render();
                  })
                  .catch((err) => {
                    const code = toErrorCode(err);
                    if (code !== "cancelled") this.errorCode = code;
                    this.render();
                  });
              },
            },
          },
          [
            el("span", { className: "row__label", text: t(loc, "ui.settings.restoreJson") }),
            el("span", { className: "row__value" }, [createIcon("chev", 14, 2)]),
          ],
        ),
      ]),
      this.importPreview
        ? el("div", { className: "callout" }, [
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
                    this.importPreview = null;
                    this.render();
                  },
                },
              }),
              el("button", {
                className: "btn btn--primary",
                text: t(loc, "ui.settings.restoreApply"),
                attrs: { type: "button" },
                on: {
                  click: () => {
                    const token = this.importPreview!.token;
                    const startGen = this.store.generation;
                    void call("apply_import", { token })
                      .then(async (snap) => {
                        this.store.applyMutationResult(snap, startGen);
                        this.settings = await call("get_settings");
                        this.importPreview = null;
                        this.toast = t(loc, "ui.settings.restoreDone");
                        announce(this.toast);
                        this.render();
                      })
                      .catch((err) => {
                        this.errorCode = toErrorCode(err);
                        this.render();
                      });
                  },
                },
              }),
            ]),
          ])
        : false,
      this.toast ? el("p", { className: "status-toast", text: this.toast }) : false,
      el("div", { className: "gap-12" }),
      el("p", { className: "note", text: t(loc, "ui.settings.encryptionNote") }),
      el("div", { className: "gap-10" }),
      el("p", { className: "note", text: t(loc, "ui.settings.webviewNote") }),
      el("div", { className: "panel-spacer" }),
      el("div", { className: "about-block" }, [
        el("p", { className: "note", text: t(loc, "ui.settings.aboutVersion", { version: settings.version }) }),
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
      this.renderError() ?? false,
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
          click: () => {
            this.pending = true;
            const startGen = this.store.generation;
            void call("erase_all", { confirmed: true })
              .then((snap) => {
                this.store.applyMutationResult(snap, startGen);
                return call("open_panel", { panel: "onboarding" });
              })
              .catch((err) => {
                this.errorCode = toErrorCode(err);
              })
              .finally(() => {
                this.pending = false;
                this.render();
              });
          },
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
