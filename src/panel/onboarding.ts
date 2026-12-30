import { call } from "../shared/api";
import type {
  ErrorCode,
  Evaluation,
  FullSettings,
  GoalInput,
  Locale,
  Preferences,
  Profile,
  Snapshot,
} from "../shared/contract";
import { append, clear, createSegmented, el } from "../shared/dom";
import { createIcon } from "../shared/icons";
import {
  errorText,
  formatMinutes,
  formatNumber,
  msg,
  parseTimeInput,
  plural,
  t,
  toErrorCode,
} from "../shared/i18n";
import type { SnapshotStore } from "../shared/store";

export type OnboardingStep = "health" | "passive" | "profile" | "estimate" | "manual";

export interface OnboardingDeps {
  getSettings: () => Promise<FullSettings>;
  evaluateProfile: (
    profile: Profile,
    foodMl: number | null,
    drinksMl: number | null,
  ) => Promise<Evaluation>;
  savePreferences: (preferences: Preferences) => Promise<Snapshot>;
  saveProfile: (profile: Profile, goal: GoalInput) => Promise<Snapshot>;
  requestNotifications: () => Promise<unknown>;
  closeWindow: () => Promise<null>;
}

const defaultDeps: OnboardingDeps = {
  getSettings: () => call("get_settings"),
  evaluateProfile: (profile, foodMl, drinksMl) =>
    call("evaluate_profile", { profile, foodMl, drinksMl }),
  savePreferences: (preferences) => call("save_preferences", { preferences }),
  saveProfile: (profile, goal) => call("save_profile", { profile, goal }),
  requestNotifications: () => call("request_notifications"),
  closeWindow: () => call("close_window"),
};

/** Pure helper: never stores which condition box was checked. */
export function screeningFromBoxes(checked: readonly boolean[]): "yes" | null {
  return checked.some(Boolean) ? "yes" : null;
}

export class OnboardingFlow {
  step: OnboardingStep = "health";
  // Local UI flags only; never persisted or transmitted.
  healthBoxes: boolean[] = [false, false, false, false, false];
  profile: Profile = {
    age: null,
    sex: null,
    weightG: null,
    heightMm: null,
    activity: "moderate",
    heat: "unknown",
    screening: null,
    professionalMl: null,
  };
  preferences: Preferences = {
    wakeMin: 7 * 60,
    sleepMin: 23 * 60,
    quickMl: 250,
    snoozeMin: 10,
    initialLevel: 3,
    sound: true,
    language: "system",
  };
  tray = true;
  heatAnswer: "no" | "yes" | null = null;
  foodMl: number | null = null;
  drinksMl = 0;
  manualGoalMl = 1800;
  evaluation: Evaluation | null = null;
  manualOrigin: "profile" | "estimate" = "profile";
  errorCode: ErrorCode | null = null;
  validationMessage: string | null = null;
  pending = false;

  private readonly deps: OnboardingDeps;

  constructor(deps: OnboardingDeps = defaultDeps) {
    this.deps = deps;
  }

  anyBoxChecked(): boolean {
    return this.healthBoxes.some(Boolean);
  }

  setBox(index: number, checked: boolean): void {
    this.healthBoxes[index] = checked;
  }

  proceedFromHealth(choice: "checked" | "unsure" | "none"): void {
    this.errorCode = null;
    this.validationMessage = null;
    if (choice === "checked") {
      if (screeningFromBoxes(this.healthBoxes) !== "yes") return;
      this.profile = { ...this.profile, screening: "yes" };
      this.step = "passive";
      return;
    }
    if (choice === "unsure") {
      this.profile = { ...this.profile, screening: "unsure" };
      this.step = "passive";
      return;
    }
    this.profile = { ...this.profile, screening: "no" };
    this.step = "profile";
  }

  setHeatExercise(answer: "no" | "yes"): void {
    this.heatAnswer = answer;
    if (answer === "no") {
      this.profile = { ...this.profile, heat: "moderate", activity: "moderate" };
    } else {
      this.profile = { ...this.profile, heat: "hot", activity: "high" };
    }
  }

  async proceedFromProfile(): Promise<void> {
    this.errorCode = null;
    this.validationMessage = null;
    if (this.profile.age !== null && this.profile.age < 18) {
      // Typing under 18 follows the same passive path as ticking the box.
      this.step = "passive";
      return;
    }
    this.pending = true;
    try {
      const ev = await this.deps.evaluateProfile(this.profile, null, this.drinksMl);
      this.evaluation = ev;
      if ((ev.status === "complete" || ev.status === "partial") && ev.pureMl !== null) {
        this.foodMl = ev.foodMl;
        this.drinksMl = ev.drinksMl ?? this.drinksMl;
        this.manualGoalMl = ev.pureMl;
        this.step = "estimate";
      } else {
        this.manualOrigin = "profile";
        this.step = "manual";
      }
    } catch (err) {
      this.errorCode = toErrorCode(err);
    } finally {
      this.pending = false;
    }
  }

  async refreshEstimate(): Promise<void> {
    this.pending = true;
    this.errorCode = null;
    try {
      const ev = await this.deps.evaluateProfile(this.profile, this.foodMl, this.drinksMl);
      this.evaluation = ev;
    } catch (err) {
      this.errorCode = toErrorCode(err);
    } finally {
      this.pending = false;
    }
  }

  async saveWakeSleep(wakeMin: number, sleepMin: number): Promise<void> {
    const next: Preferences = { ...this.preferences, wakeMin, sleepMin };
    this.errorCode = null;
    try {
      await this.deps.savePreferences(next);
      this.preferences = next;
    } catch (err) {
      this.errorCode = toErrorCode(err);
    }
  }

  async finishPassive(): Promise<boolean> {
    if (this.pending) return false;
    this.pending = true;
    this.errorCode = null;
    try {
      // Never pass which box was checked; only screening + optional professional note.
      await this.deps.saveProfile(this.profile, { method: "off" });
      await this.deps.closeWindow();
      return true;
    } catch (err) {
      this.errorCode = toErrorCode(err);
      return false;
    } finally {
      this.pending = false;
    }
  }

  async finishCalculated(): Promise<boolean> {
    if (this.pending || !this.evaluation || this.evaluation.pureMl === null) return false;
    const foodMl = this.foodMl ?? this.evaluation.foodMl ?? 0;
    this.pending = true;
    this.errorCode = null;
    try {
      await this.deps.saveProfile(this.profile, {
        method: "efsa2010-v1",
        foodMl,
        drinksMl: this.drinksMl,
      });
      await this.deps.requestNotifications();
      await this.deps.closeWindow();
      return true;
    } catch (err) {
      this.errorCode = toErrorCode(err);
      return false;
    } finally {
      this.pending = false;
    }
  }

  async finishManual(pureMl: number): Promise<boolean> {
    if (this.pending) return false;
    this.pending = true;
    this.errorCode = null;
    try {
      await this.deps.saveProfile(this.profile, { method: "manual", pureMl });
      await this.deps.requestNotifications();
      await this.deps.closeWindow();
      return true;
    } catch (err) {
      this.errorCode = toErrorCode(err);
      return false;
    } finally {
      this.pending = false;
    }
  }
}

export class OnboardingView {
  private readonly container: HTMLElement;
  private readonly store: SnapshotStore;
  private readonly flow = new OnboardingFlow();
  private locale: Locale = "pt-BR";
  private wakeOpen = false;
  private editFoodOpen = false;
  private editDrinksOpen = false;
  private ageDraft = "";
  private profDraft = "";
  private manualDraft = "1800";
  private initialized = false;

  constructor(container: HTMLElement, store: SnapshotStore) {
    this.container = container;
    this.store = store;
  }

  async mount(): Promise<void> {
    if (this.store.snapshot) {
      this.locale = this.store.snapshot.locale;
    }
    this.render();
    try {
      const settings = await call("get_settings");
      this.flow.profile = { ...settings.profile };
      this.flow.preferences = { ...settings.preferences };
      this.flow.tray = settings.tray;
      this.ageDraft = settings.profile.age !== null ? String(settings.profile.age) : "";
      this.profDraft =
        settings.profile.professionalMl !== null ? String(settings.profile.professionalMl) : "";
      if (settings.profile.heat === "moderate") this.flow.heatAnswer = "no";
      else if (settings.profile.heat === "hot") this.flow.heatAnswer = "yes";

      if (import.meta.env.DEV || import.meta.env.MODE === "mock") {
        await this.applyPreviewStep();
      }
    } catch (err) {
      this.flow.errorCode = toErrorCode(err);
    }
    this.initialized = true;
    this.render();
  }

  private async applyPreviewStep(): Promise<void> {
    const step = new URLSearchParams(window.location.search).get("step");
    if (!step) return;
    if (step === "health-checked") {
      this.flow.setBox(1, true);
      this.flow.step = "health";
    } else if (step === "passive") {
      this.flow.profile.screening = "yes";
      this.flow.step = "passive";
    } else if (step === "profile") {
      this.flow.profile = { ...this.flow.profile, screening: "no", age: 30, sex: "m", heat: "moderate", activity: "moderate" };
      this.ageDraft = "30";
      this.flow.heatAnswer = "no";
      this.flow.drinksMl = 0;
      this.flow.step = "profile";
    } else if (step === "estimate") {
      this.flow.profile = { ...this.flow.profile, screening: "no", age: 30, sex: "m", heat: "moderate", activity: "moderate" };
      this.ageDraft = "30";
      this.flow.heatAnswer = "no";
      this.flow.drinksMl = 0;
      await this.flow.proceedFromProfile();
    } else if (step === "manual") {
      this.flow.profile = { ...this.flow.profile, screening: "no", age: 30, sex: "m", heat: "hot", activity: "high" };
      this.ageDraft = "30";
      this.flow.heatAnswer = "yes";
      await this.flow.proceedFromProfile();
    }
  }

  updateLocale(locale: Locale): void {
    this.locale = locale;
    if (this.initialized) this.render();
  }

  private renderError(): HTMLElement | null {
    if (this.flow.validationMessage) {
      return el("p", {
        className: "panel-error-box",
        text: this.flow.validationMessage,
        attrs: { role: "alert" },
      });
    }
    if (this.flow.errorCode) {
      const text = errorText(this.locale, this.flow.errorCode);
      if (text) {
        return el("p", { className: "panel-error-box", text, attrs: { role: "alert" } });
      }
    }
    return null;
  }

  private renderWakeSleepBlock(): HTMLElement {
    const loc = this.locale;
    const prefs = this.flow.preferences;
    const rangeText = t(loc, "ui.onboarding.wakeSleepRange", {
      wake: formatMinutes(prefs.wakeMin),
      sleep: formatMinutes(prefs.sleepMin),
    });

    const row = el(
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
        el("span", { className: "row__label", text: t(loc, "ui.onboarding.wakeSleepRow") }),
        el("span", { className: "row__value" }, [rangeText, createIcon("chev", 14, 2)]),
      ],
    );

    const wrapper = el("div", { className: "rows" }, [row]);
    if (this.wakeOpen) {
      const wakeInput = el("input", {
        className: "time-input",
        attrs: { id: "onb-wake", type: "time", value: formatMinutes(prefs.wakeMin) },
      });
      wakeInput.value = formatMinutes(prefs.wakeMin);
      const sleepInput = el("input", {
        className: "time-input",
        attrs: { id: "onb-sleep", type: "time", value: formatMinutes(prefs.sleepMin) },
      });
      sleepInput.value = formatMinutes(prefs.sleepMin);

      const commitTimes = (): void => {
        const w = parseTimeInput(wakeInput.value);
        const s = parseTimeInput(sleepInput.value);
        if (w !== null && s !== null && w !== s) {
          void this.flow.saveWakeSleep(w, s).then(() => this.render());
        }
      };
      wakeInput.addEventListener("change", commitTimes);
      sleepInput.addEventListener("change", commitTimes);

      wrapper.appendChild(
        el("div", { className: "row-expand" }, [
          el("div", { className: "row-expand__item" }, [
            el("label", { className: "row-expand__label", text: t(loc, "ui.onboarding.wakeTime"), attrs: { for: "onb-wake" } }),
            wakeInput,
          ]),
          el("div", { className: "row-expand__item" }, [
            el("label", { className: "row-expand__label", text: t(loc, "ui.onboarding.sleepTime"), attrs: { for: "onb-sleep" } }),
            sleepInput,
          ]),
        ]),
      );
    }
    return wrapper;
  }

  private renderIntervalText(intervalMin: number | null): string {
    if (!intervalMin) return "";
    const hours = Math.floor(intervalMin / 60);
    const mins = intervalMin % 60;
    if (hours > 0 && mins === 0) {
      return plural(this.locale, "ui.onboarding.intervalHours", hours, { hours });
    }
    if (hours === 0) {
      return plural(this.locale, "ui.onboarding.intervalMinutes", mins, { minutes: mins });
    }
    return t(this.locale, "ui.onboarding.intervalHoursMinutes", { hours, minutes: mins });
  }

  render(): void {
    const loc = this.locale;
    clear(this.container);

    const shell = el("main", { className: "panel-shell" });
    const body = el("div", { className: "panel-body" });
    const footer = el("div", { className: "panel-footer" });

    if (this.flow.step === "health") {
      this.renderHealth(body, footer, loc);
    } else if (this.flow.step === "passive") {
      this.renderPassive(body, footer, loc);
    } else if (this.flow.step === "profile") {
      this.renderProfile(body, footer, loc);
    } else if (this.flow.step === "estimate") {
      this.renderEstimate(body, footer, loc);
    } else {
      this.renderManual(body, footer, loc);
    }

    shell.append(body, footer);
    this.container.appendChild(shell);
  }

  private renderHealth(body: HTMLElement, footer: HTMLElement, loc: Locale): void {
    const checks = [1, 2, 3, 4, 5].map((num, idx) => {
      const id = `health-check-${num}`;
      const input = el("input", {
        className: "check-row__input",
        attrs: { id, type: "checkbox" },
        on: {
          change: () => {
            this.flow.setBox(idx, input.checked);
            this.render();
          },
        },
      });
      input.checked = Boolean(this.flow.healthBoxes[idx]);

      return el("label", { className: "check-row", attrs: { for: id } }, [
        input,
        el("span", { className: "check-row__box", attrs: { "aria-hidden": "true" } }, [
          input.checked ? createIcon("check", 14, 3) : false,
        ]),
        el("span", { className: "check-row__text", text: t(loc, `ui.onboarding.healthCheck${num}`) }),
      ]);
    });

    append(
      body,
      this.renderError(),
      el("h1", { className: "panel-title-lg", text: t(loc, "ui.onboarding.healthTitle") }),
      el("p", { className: "panel-sub", text: t(loc, "ui.onboarding.healthSub") }),
      el("div", { className: "gap-12" }),
      el("fieldset", { className: "fieldset" }, [
        el("legend", { className: "sr-only", text: t(loc, "ui.onboarding.healthGroup") }),
        el("div", { className: "check-list" }, checks),
      ]),
      el("div", { className: "gap-10" }),
      el("p", { className: "note", text: t(loc, "ui.onboarding.healthNote") }),
      el("div", { className: "panel-spacer" }),
    );

    if (this.flow.anyBoxChecked()) {
      footer.appendChild(
        el("button", {
          className: "btn btn--primary btn--fill",
          text: t(loc, "ui.onboarding.continueNoCalc"),
          attrs: { type: "button" },
          on: {
            click: () => {
              this.flow.proceedFromHealth("checked");
              this.render();
            },
          },
        }),
      );
    } else {
      footer.appendChild(
        el("div", { className: "actions-row" }, [
          el("button", {
            className: "btn btn--secondary",
            text: t(loc, "ui.onboarding.notSure"),
            attrs: { type: "button" },
            on: {
              click: () => {
                this.flow.proceedFromHealth("unsure");
                this.render();
              },
            },
          }),
          el("button", {
            className: "btn btn--primary",
            text: t(loc, "ui.onboarding.none"),
            attrs: { type: "button" },
            on: {
              click: () => {
                this.flow.proceedFromHealth("none");
                this.render();
              },
            },
          }),
        ]),
      );
    }
  }

  private renderPassive(body: HTMLElement, footer: HTMLElement, loc: Locale): void {
    const profInput = el("input", {
      className: "field__input",
      attrs: {
        id: "onb-professional-ml",
        type: "number",
        inputmode: "numeric",
        min: "1",
        max: "10000",
        placeholder: t(loc, "ui.onboarding.professionalPlaceholder"),
        value: this.profDraft,
      },
      on: {
        input: () => {
          this.profDraft = profInput.value;
          this.flow.validationMessage = null;
        },
      },
    });
    profInput.value = this.profDraft;

    append(
      body,
      this.renderError(),
      el("h1", { className: "panel-title-lg", text: t(loc, "ui.onboarding.passiveTitle") }),
      el("p", { className: "panel-sub", text: t(loc, "ui.onboarding.passiveSub") }),
      el("div", { className: "gap-18" }),
      el("label", {
        className: "panel-section-label",
        text: t(loc, "ui.onboarding.professionalNoteLabel"),
        attrs: { for: "onb-professional-ml" },
      }),
      el("div", { className: "field" }, [
        profInput,
        el("span", { className: "field__unit", text: t(loc, "ui.onboarding.professionalUnit") }),
      ]),
      el("div", { className: "gap-8" }),
      el("p", { className: "note", text: t(loc, "ui.onboarding.professionalNoteHelp") }),
      el("div", { className: "gap-18" }),
      el("p", { className: "note note--body", text: t(loc, "ui.onboarding.professionalNoteFooter") }),
      !this.flow.tray
        ? el("p", { className: "note", text: t(loc, "ui.onboarding.noTrayNote") })
        : false,
      el("div", { className: "panel-spacer" }),
    );

    footer.appendChild(
      el("div", { className: "actions-row" }, [
        el("button", {
          className: "btn btn--secondary",
          text: t(loc, "ui.onboarding.back"),
          attrs: { type: "button", disabled: this.flow.pending || undefined },
          on: {
            click: () => {
              this.flow.step = "health";
              this.flow.validationMessage = null;
              this.render();
            },
          },
        }),
        el("button", {
          className: "btn btn--primary",
          text: t(loc, "ui.onboarding.start"),
          attrs: { type: "button", disabled: this.flow.pending || undefined },
          on: {
            click: () => {
              const trimmed = this.profDraft.trim();
              if (trimmed === "") {
                this.flow.profile = { ...this.flow.profile, professionalMl: null };
              } else {
                const parsed = Math.round(Number(trimmed));
                if (!Number.isFinite(parsed) || parsed < 1 || parsed > 10_000) {
                  this.flow.validationMessage = t(loc, "ui.onboarding.invalidProfessional");
                  this.render();
                  return;
                }
                this.flow.profile = { ...this.flow.profile, professionalMl: parsed };
              }
              void this.flow.finishPassive().then(() => this.render());
            },
          },
        }),
      ]),
    );
  }

  private renderProfile(body: HTMLElement, footer: HTMLElement, loc: Locale): void {
    const ageNum = this.ageDraft.trim() === "" ? 30 : Math.round(Number(this.ageDraft));
    const ageUnit = plural(loc, "ui.onboarding.ageUnit", Number.isFinite(ageNum) ? ageNum : 30).replace(
      /^\d+\s*/,
      "",
    );
    const ageInput = el("input", {
      className: "field__input",
      attrs: {
        id: "onb-age",
        type: "number",
        inputmode: "numeric",
        min: "1",
        max: "120",
        value: this.ageDraft,
      },
      on: {
        input: () => {
          this.ageDraft = ageInput.value;
          const trimmed = ageInput.value.trim();
          const parsed = Math.round(Number(trimmed));
          this.flow.profile = {
            ...this.flow.profile,
            age: trimmed === "" ? null : Number.isFinite(parsed) ? parsed : null,
          };
          this.flow.validationMessage = null;
        },
      },
    });
    ageInput.value = this.ageDraft;

    const sexValue: "f" | "m" | "skip" =
      this.flow.profile.sex === "f" ? "f" : this.flow.profile.sex === "m" ? "m" : "skip";
    const drinksValue: "0" | "300" | "600" =
      this.flow.drinksMl >= 600 ? "600" : this.flow.drinksMl >= 300 ? "300" : "0";

    append(
      body,
      this.renderError(),
      el("h1", { className: "panel-title-lg", text: t(loc, "ui.onboarding.profileTitle") }),
      el("p", { className: "panel-sub", text: t(loc, "ui.onboarding.profileSub") }),
      el("div", { className: "gap-18" }),
      el("label", {
        className: "panel-section-label",
        text: t(loc, "ui.onboarding.ageLabel"),
        attrs: { for: "onb-age" },
      }),
      el("div", { className: "field" }, [
        ageInput,
        el("span", { className: "field__unit", text: ageUnit }),
      ]),
      el("div", { className: "gap-16" }),
      el("p", { className: "panel-section-label", text: t(loc, "ui.onboarding.sexLabel") }),
      createSegmented({
        ariaLabel: t(loc, "ui.onboarding.sexLabel"),
        selected: sexValue,
        items: [
          { value: "f", label: t(loc, "ui.onboarding.sexFemale") },
          { value: "m", label: t(loc, "ui.onboarding.sexMale") },
          { value: "skip", label: t(loc, "ui.onboarding.sexSkip") },
        ],
        onSelect: (val) => {
          this.flow.profile = { ...this.flow.profile, sex: val === "skip" ? null : val };
          this.render();
        },
      }),
      el("div", { className: "gap-16" }),
      el("p", { className: "panel-section-label", text: t(loc, "ui.onboarding.otherDrinksLabel") }),
      createSegmented({
        ariaLabel: t(loc, "ui.onboarding.otherDrinksLabel"),
        selected: drinksValue,
        items: [
          { value: "0", label: t(loc, "ui.onboarding.drinksNone") },
          { value: "300", label: t(loc, "ui.onboarding.drinksModerate") },
          { value: "600", label: t(loc, "ui.onboarding.drinksHigh") },
        ],
        onSelect: (val) => {
          this.flow.drinksMl = Number(val);
          this.render();
        },
      }),
      el("div", { className: "gap-16" }),
      el("p", { className: "panel-section-label", text: t(loc, "ui.onboarding.heatExerciseLabel") }),
      createSegmented({
        ariaLabel: t(loc, "ui.onboarding.heatExerciseLabel"),
        selected: this.flow.heatAnswer,
        items: [
          { value: "no", label: t(loc, "ui.onboarding.no") },
          { value: "yes", label: t(loc, "ui.onboarding.yes") },
        ],
        onSelect: (val) => {
          this.flow.setHeatExercise(val);
          this.render();
        },
      }),
      el("div", { className: "gap-10" }),
      this.renderWakeSleepBlock(),
      el("div", { className: "panel-spacer" }),
    );

    footer.appendChild(
      el("div", { className: "actions-row" }, [
        el("button", {
          className: "btn btn--secondary",
          text: t(loc, "ui.onboarding.back"),
          attrs: { type: "button", disabled: this.flow.pending || undefined },
          on: {
            click: () => {
              this.flow.step = "health";
              this.flow.validationMessage = null;
              this.render();
            },
          },
        }),
        el("button", {
          className: "btn btn--primary",
          text: t(loc, "ui.onboarding.continue"),
          attrs: { type: "button", disabled: this.flow.pending || undefined },
          on: {
            click: () => {
              const trimmed = this.ageDraft.trim();
              if (trimmed !== "") {
                const parsed = Math.round(Number(trimmed));
                if (!Number.isFinite(parsed) || parsed < 1 || parsed > 120) {
                  this.flow.validationMessage = t(loc, "ui.onboarding.invalidAge");
                  this.render();
                  return;
                }
                this.flow.profile = { ...this.flow.profile, age: parsed };
              } else {
                this.flow.profile = { ...this.flow.profile, age: null };
              }
              void this.flow.proceedFromProfile().then(() => this.render());
            },
          },
        }),
      ]),
    );
  }

  private renderEstimate(body: HTMLElement, footer: HTMLElement, loc: Locale): void {
    const ev = this.flow.evaluation;
    const pureMl = ev?.pureMl ?? 0;
    const totalMl = ev?.totalMl ?? 0;
    const foodMl = this.flow.foodMl ?? ev?.foodMl ?? 0;
    const drinksMl = this.flow.drinksMl;

    const foodRow = el(
      "button",
      {
        className: "row row--button",
        attrs: { type: "button", "aria-expanded": String(this.editFoodOpen) },
        on: {
          click: () => {
            this.editFoodOpen = !this.editFoodOpen;
            this.render();
          },
        },
      },
      [
        el("span", { className: "row__label", text: t(loc, "ui.onboarding.fromFood") }),
        el("span", { className: "row__value" }, [
          t(loc, "ui.onboarding.minusMlValue", { ml: formatNumber(loc, foodMl) }),
          createIcon("chev", 14, 2),
        ]),
      ],
    );

    const drinksRow = el(
      "button",
      {
        className: "row row--button",
        attrs: { type: "button", "aria-expanded": String(this.editDrinksOpen) },
        on: {
          click: () => {
            this.editDrinksOpen = !this.editDrinksOpen;
            this.render();
          },
        },
      },
      [
        el("span", { className: "row__label", text: t(loc, "ui.onboarding.otherDrinksRow") }),
        el("span", { className: "row__value" }, [
          t(loc, "ui.onboarding.mlValue", { ml: formatNumber(loc, drinksMl) }),
          createIcon("chev", 14, 2),
        ]),
      ],
    );

    const rows = el("div", { className: "rows" }, [
      el("div", { className: "row" }, [
        el("span", { className: "row__label", text: t(loc, "ui.onboarding.efsaRef") }),
        el("span", {
          className: "row__value row__value--plain",
          text: t(loc, "ui.onboarding.mlValue", { ml: formatNumber(loc, totalMl) }),
        }),
      ]),
      foodRow,
    ]);

    if (this.editFoodOpen) {
      const foodInput = el("input", {
        className: "field__input",
        attrs: {
          id: "onb-edit-food",
          type: "number",
          inputmode: "numeric",
          min: "0",
          max: String(totalMl),
          value: String(foodMl),
          "aria-label": t(loc, "ui.onboarding.editFoodAria"),
        },
        on: {
          change: () => {
            const parsed = Math.max(0, Math.min(totalMl, Math.round(Number(foodInput.value) || 0)));
            this.flow.foodMl = parsed;
            void this.flow.refreshEstimate().then(() => this.render());
          },
        },
      });
      foodInput.value = String(foodMl);
      rows.appendChild(
        el("div", { className: "row-expand" }, [
          el("div", { className: "field" }, [
            foodInput,
            el("span", { className: "field__unit", text: "ml" }),
          ]),
        ]),
      );
    }

    rows.appendChild(drinksRow);
    if (this.editDrinksOpen) {
      const drinksInput = el("input", {
        className: "field__input",
        attrs: {
          id: "onb-edit-drinks",
          type: "number",
          inputmode: "numeric",
          min: "0",
          max: String(totalMl),
          value: String(drinksMl),
          "aria-label": t(loc, "ui.onboarding.editDrinksAria"),
        },
        on: {
          change: () => {
            const parsed = Math.max(0, Math.min(totalMl, Math.round(Number(drinksInput.value) || 0)));
            this.flow.drinksMl = parsed;
            void this.flow.refreshEstimate().then(() => this.render());
          },
        },
      });
      drinksInput.value = String(drinksMl);
      rows.appendChild(
        el("div", { className: "row-expand" }, [
          el("div", { className: "field" }, [
            drinksInput,
            el("span", { className: "field__unit", text: "ml" }),
          ]),
        ]),
      );
    }

    append(
      body,
      this.renderError(),
      el("h1", { className: "panel-title-lg", text: t(loc, "ui.onboarding.estimateTitle") }),
      el("div", { className: "gap-16" }),
      el("div", { className: "goal-display" }, [
        el("span", { className: "goal-display__num", text: formatNumber(loc, pureMl) }),
        el("span", { className: "goal-display__unit", text: t(loc, "ui.onboarding.mlPerDay") }),
      ]),
      el("div", { className: "gap-6" }),
      ev?.intervalMin
        ? el("p", { className: "note note--body", text: this.renderIntervalText(ev.intervalMin) })
        : false,
      el("div", { className: "gap-16" }),
      rows,
      el("div", { className: "gap-12" }),
      el("p", { className: "note", text: t(loc, "ui.onboarding.estimateNote") }),
      this.flow.profile.age !== null && this.flow.profile.age >= 65
        ? el("p", { className: "note", text: t(loc, "ui.onboarding.seniorNote") })
        : false,
      !this.flow.tray
        ? el("p", { className: "note", text: t(loc, "ui.onboarding.noTrayNote") })
        : false,
      el("div", { className: "panel-spacer" }),
    );

    footer.append(
      el("button", {
        className: "btn btn--primary btn--fill",
        text: t(loc, "ui.onboarding.useGoalMl", { ml: formatNumber(loc, pureMl) }),
        attrs: { type: "button", disabled: this.flow.pending || pureMl <= 0 || undefined },
        on: { click: () => void this.flow.finishCalculated().then(() => this.render()) },
      }),
      el("button", {
        className: "btn btn--link btn--fill",
        text: t(loc, "ui.onboarding.chooseOther"),
        attrs: { type: "button", disabled: this.flow.pending || undefined },
        on: {
          click: () => {
            this.manualDraft = String(pureMl || 1800);
            this.flow.manualOrigin = "estimate";
            this.flow.step = "manual";
            this.flow.errorCode = null;
            this.render();
          },
        },
      }),
    );
  }

  private renderManual(body: HTMLElement, footer: HTMLElement, loc: Locale): void {
    const reason = this.flow.evaluation?.reason;
    const subText =
      reason && reason !== "ready" && reason !== "missingDrinks"
        ? msg(loc, `evaluation.${reason}`, t(loc, "ui.onboarding.manualSub"))
        : t(loc, "ui.onboarding.manualSub");

    const goalInput = el("input", {
      className: "field__input",
      attrs: {
        id: "onb-manual-goal",
        type: "number",
        inputmode: "numeric",
        min: "1",
        max: "10000",
        value: this.manualDraft,
        "aria-label": t(loc, "ui.onboarding.manualTitle"),
      },
      on: {
        input: () => {
          this.manualDraft = goalInput.value;
          this.flow.validationMessage = null;
        },
      },
    });
    goalInput.value = this.manualDraft;

    append(
      body,
      this.renderError(),
      el("h1", { className: "panel-title-lg", text: t(loc, "ui.onboarding.manualTitle") }),
      el("p", { className: "panel-sub", text: subText }),
      el("div", { className: "gap-18" }),
      el("div", { className: "field" }, [
        goalInput,
        el("span", { className: "field__unit", text: t(loc, "ui.onboarding.mlPerDay") }),
      ]),
      el("div", { className: "gap-12" }),
      el("p", { className: "note", text: t(loc, "ui.onboarding.manualWarning") }),
      el("div", { className: "gap-18" }),
      this.renderWakeSleepBlock(),
      !this.flow.tray
        ? el("p", { className: "note", text: t(loc, "ui.onboarding.noTrayNote") })
        : false,
      el("div", { className: "panel-spacer" }),
    );

    footer.appendChild(
      el("div", { className: "actions-row" }, [
        el("button", {
          className: "btn btn--secondary",
          text: t(loc, "ui.onboarding.back"),
          attrs: { type: "button", disabled: this.flow.pending || undefined },
          on: {
            click: () => {
              this.flow.step = this.flow.manualOrigin;
              this.flow.validationMessage = null;
              this.render();
            },
          },
        }),
        el("button", {
          className: "btn btn--primary",
          text: t(loc, "ui.onboarding.useGoal"),
          attrs: { type: "button", disabled: this.flow.pending || undefined },
          on: {
            click: () => {
              const parsed = Math.round(Number(this.manualDraft));
              if (!Number.isFinite(parsed) || parsed < 1 || parsed > 10_000) {
                this.flow.validationMessage = t(loc, "ui.onboarding.invalidGoal");
                this.render();
                return;
              }
              void this.flow.finishManual(parsed).then(() => this.render());
            },
          },
        }),
      ]),
    );
  }
}
