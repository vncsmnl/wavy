import { preferences as defaultPreferences } from "../shared/fixtures";
import { call } from "../shared/api";
import type {
  BreakKind,
  ErrorCode,
  Evaluation,
  GoalInput,
  Locale,
  PermissionState,
  Preferences,
  Profile,
  Snapshot,
} from "../shared/contract";
import {
  append,
  captureFocus,
  clear,
  createSegmented,
  createSwitch,
  el,
} from "../shared/dom";
import {
  createDeductionDraft,
  createDeductionRows,
  createTimeRangeRows,
  createUnitField,
  parseDeduction,
  createErrorBanner,
  renderErrorShell,
  restoreViewFocus,
  seedDeductionDraft,
  setDeductionDraft,
  validateDeductions,
  type DeductionDraft,
} from "../shared/fields";
import { createIcon } from "../shared/icons";
import {
  errorText,
  formatMinutes,
  formatNumber,
  msg,
  plural,
  t,
  toErrorCode,
} from "../shared/i18n";
import type { SnapshotStore } from "../shared/store";
import { breakKinds } from "../shared/breaks";
import { renderSegmentSelection } from "./segment-arrival";

export type OnboardingStep =
  | "health"
  | "passive"
  | "profile"
  | "estimate"
  | "manual"
  | "notifNotice"
  | "breaks";

export interface OnboardingDeps {
  evaluateProfile: (
    profile: Profile,
    foodMl: number | null,
    drinksMl: number | null,
  ) => Promise<Evaluation>;
  savePreferences: (preferences: Preferences) => Promise<Snapshot>;
  saveProfile: (profile: Profile, goal: GoalInput) => Promise<Snapshot>;
  requestNotifications: () => Promise<PermissionState | unknown>;
  closeWindow: () => Promise<null>;
  isAlive?: () => boolean;
}

const defaultDeps: OnboardingDeps = {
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

/** Locale key of the line that says where Wavy is once this window closes. */
export function homeKey(tray: boolean, userAgent = navigator.userAgent): string {
  if (!tray) return "ui.onboarding.home.menu";
  if (userAgent.includes("Windows")) return "ui.onboarding.home.windows";
  return userAgent.includes("Macintosh") ? "ui.onboarding.home.mac" : "ui.onboarding.home.tray";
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
  preferences: Preferences = structuredClone(defaultPreferences);
  tray = true;
  notifications: PermissionState = "unknown";
  breakChoices: Record<BreakKind, boolean> = { eyes: false, posture: false, move: false };
  private finalGoal: GoalInput | null = null;
  private breakOrigin: OnboardingStep = "health";
  private breakBack: OnboardingStep = "health";
  heatAnswer: "no" | "yes" | null = null;
  foodDraft: DeductionDraft = createDeductionDraft(null);
  drinksDraft: DeductionDraft = createDeductionDraft(0);
  lastTotalMl = 2500;
  evaluation: Evaluation | null = null;
  manualOrigin: "profile" | "estimate" = "profile";
  errorCode: ErrorCode | null = null;
  validationMessage: string | null = null;
  pending = false;
  private disposed = false;
  private evalSeq = 0;
  private evalKey: string | null = null;
  private savePrefsQueue: Promise<void> = Promise.resolve();
  private readonly deps: OnboardingDeps;

  constructor(deps: OnboardingDeps = defaultDeps) {
    this.deps = deps;
  }

  dispose(): void {
    this.disposed = true;
  }

  private alive(): boolean {
    return !this.disposed && (this.deps.isAlive?.() ?? true);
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
    this.profile =
      answer === "no"
        ? { ...this.profile, heat: "moderate", activity: "moderate" }
        : { ...this.profile, heat: "hot", activity: "high" };
  }

  private makeEvalKey(profile: Profile, foodMl: number | null, drinksMl: number): string {
    return JSON.stringify([profile, foodMl, drinksMl]);
  }

  maxDeductionMl(): number {
    return this.evaluation?.totalMl ?? this.lastTotalMl;
  }

  async proceedFromProfile(): Promise<void> {
    if (this.pending || !this.alive()) return;
    this.errorCode = null;
    this.validationMessage = null;
    if (this.profile.age !== null && this.profile.age < 18) {
      // Typing under 18 follows the same passive path as ticking the box.
      this.step = "passive";
      return;
    }
    this.pending = true;
    const seq = ++this.evalSeq;
    const parsedDrinks = parseDeduction(this.drinksDraft, this.maxDeductionMl());
    const reqDrinks = parsedDrinks.ok ? parsedDrinks.value : 0;
    const profileSnap = { ...this.profile };
    try {
      const ev = await this.deps.evaluateProfile(profileSnap, null, reqDrinks);
      if (!this.alive() || seq !== this.evalSeq) return;
      this.evaluation = ev;
      if (ev.totalMl !== null) this.lastTotalMl = ev.totalMl;
      if ((ev.status === "complete" || ev.status === "partial") && ev.pureMl !== null) {
        const drinksMl = ev.drinksMl ?? reqDrinks;
        setDeductionDraft(this.foodDraft, ev.foodMl);
        setDeductionDraft(this.drinksDraft, drinksMl);
        this.evalKey = this.makeEvalKey(profileSnap, ev.foodMl, drinksMl);
        this.step = "estimate";
      } else {
        this.evalKey = null;
        this.manualOrigin = "profile";
        this.step = "manual";
      }
    } catch (err) {
      if (this.alive() && seq === this.evalSeq) this.errorCode = toErrorCode(err);
    } finally {
      if (seq === this.evalSeq) this.pending = false;
    }
  }

  async refreshEstimate(): Promise<void> {
    if (!this.alive()) return;
    const seq = ++this.evalSeq;
    const maxMl = this.maxDeductionMl();
    const parsedFood = parseDeduction(this.foodDraft, maxMl);
    const parsedDrinks = parseDeduction(this.drinksDraft, maxMl);
    const reqFood = parsedFood.ok ? parsedFood.value : null;
    const reqDrinks = parsedDrinks.ok ? parsedDrinks.value : 0;
    const profileSnap = { ...this.profile };
    this.pending = true;
    this.errorCode = null;
    // Clear the old estimate now: a failure must not leave it beside the new amount.
    this.evaluation = null;
    this.evalKey = null;
    try {
      const ev = await this.deps.evaluateProfile(profileSnap, reqFood, reqDrinks);
      if (!this.alive() || seq !== this.evalSeq) return;
      this.evaluation = ev;
      if (ev.totalMl !== null) this.lastTotalMl = ev.totalMl;
      seedDeductionDraft(this.foodDraft, ev.foodMl);
      seedDeductionDraft(this.drinksDraft, ev.drinksMl);
      this.evalKey = ev.pureMl !== null ? this.makeEvalKey(profileSnap, reqFood, reqDrinks) : null;
    } catch (err) {
      if (this.alive() && seq === this.evalSeq) this.errorCode = toErrorCode(err);
    } finally {
      if (seq === this.evalSeq) this.pending = false;
    }
  }

  saveWakeSleep(wakeMin: number, sleepMin: number): Promise<void> {
    // Serialize preference saves so rapid edits never overwrite each other out of order.
    this.savePrefsQueue = this.savePrefsQueue.then(async () => {
      if (!this.alive()) return;
      const next: Preferences = { ...this.preferences, wakeMin, sleepMin };
      this.errorCode = null;
      try {
        await this.deps.savePreferences(next);
        if (!this.alive()) return;
        this.preferences = next;
      } catch (err) {
        if (this.alive()) this.errorCode = toErrorCode(err);
      }
    });
    return this.savePrefsQueue;
  }

  private async finish(goal: GoalInput, askNotifications: boolean): Promise<boolean> {
    if (this.pending || !this.alive()) return false;
    this.pending = true;
    this.errorCode = null;
    this.finalGoal = goal;
    this.breakOrigin = this.step;
    this.breakBack = this.step;
    try {
      if (askNotifications) {
        let permission: unknown;
        try {
          permission = await this.deps.requestNotifications();
        } catch {
          permission = "denied";
        }
        if (!this.alive()) return false;
        if (permission === "granted" || permission === "denied" || permission === "unsupported") {
          this.notifications = permission;
        } else {
          this.notifications = "unknown";
        }
        if (this.notifications === "denied" || this.notifications === "unsupported") {
          this.step = "notifNotice";
          this.breakBack = "notifNotice";
          return true;
        }
      }
      this.step = "breaks";
      return true;
    } finally {
      this.pending = false;
    }
  }

  continueFromNotice(): void {
    this.step = "breaks";
  }

  backFromBreaks(): void {
    this.errorCode = null;
    this.step = this.breakBack;
  }

  backFromNotice(): void {
    this.errorCode = null;
    this.step = this.breakOrigin;
  }

  async finishBreaks(): Promise<boolean> {
    if (this.pending || !this.alive() || !this.finalGoal) return false;
    this.pending = true;
    this.errorCode = null;
    try {
      await this.savePrefsQueue;
      if (!this.alive()) return false;
      if (this.errorCode) return false;
      // Nobody was asked yet on the paths without a water goal.
      if (this.notifications === "unknown" && breakKinds.some((kind) => this.breakChoices[kind])) {
        try {
          this.notifications = (await this.deps.requestNotifications()) as PermissionState;
        } catch {
          this.notifications = "denied";
        }
        if (!this.alive()) return false;
      }
      // Some Linux desktops never say. The engine opens the widget when a notification is refused.
      const refused = this.notifications === "denied" || this.notifications === "unsupported";
      const enabled = refused ? "quiet" : "notify";
      const breaks = { ...this.preferences.breaks };
      let changed = false;
      for (const kind of breakKinds) {
        const alert = this.breakChoices[kind] ? enabled : "off";
        if (alert === breaks[kind].alert) continue;
        breaks[kind] = { ...breaks[kind], alert };
        changed = true;
      }
      if (changed) {
        const preferences = { ...this.preferences, breaks };
        await this.deps.savePreferences(preferences);
        if (!this.alive()) return false;
        this.preferences = preferences;
      }
      await this.deps.saveProfile(this.profile, this.finalGoal);
      if (!this.alive()) return false;
      await this.deps.closeWindow();
      return true;
    } catch (err) {
      if (this.alive()) this.errorCode = toErrorCode(err);
      return false;
    } finally {
      this.pending = false;
    }
  }

  finishPassive(): Promise<boolean> {
    // Never pass which box was checked; only screening + optional professional note.
    return this.finish({ method: "off" }, false);
  }

  async finishCalculated(): Promise<boolean> {
    if (this.pending || !this.alive()) return false;
    const valid = validateDeductions(this.foodDraft, this.drinksDraft, this.maxDeductionMl());
    if (!valid.ok) {
      this.errorCode = "invalidInput";
      return false;
    }
    const targetKey = this.makeEvalKey(this.profile, valid.foodMl, valid.drinksMl);
    if (!this.evaluation || this.evaluation.pureMl === null || this.evalKey !== targetKey) {
      this.pending = true;
      this.errorCode = null;
      this.evaluation = null;
      try {
        const ev = await this.deps.evaluateProfile(this.profile, valid.foodMl, valid.drinksMl);
        if (!this.alive()) return false;
        this.evaluation = ev;
        if (ev.totalMl !== null) this.lastTotalMl = ev.totalMl;
        this.evalKey = ev.pureMl !== null ? targetKey : null;
        const recheck = validateDeductions(
          this.foodDraft,
          this.drinksDraft,
          this.maxDeductionMl(),
        );
        if (
          !recheck.ok ||
          recheck.foodMl !== valid.foodMl ||
          recheck.drinksMl !== valid.drinksMl ||
          ev.pureMl === null
        ) {
          if (!recheck.ok) this.errorCode = "invalidInput";
          return false;
        }
      } catch (err) {
        if (this.alive()) this.errorCode = toErrorCode(err);
        return false;
      } finally {
        this.pending = false;
      }
    }
    return this.finish(
      { method: "efsa2010-v1", foodMl: valid.foodMl, drinksMl: valid.drinksMl },
      true,
    );
  }

  finishManual(pureMl: number): Promise<boolean> {
    return this.finish({ method: "manual", pureMl }, true);
  }


}

export class OnboardingView {
  private readonly container: HTMLElement;
  private readonly store: SnapshotStore;
  private readonly flow: OnboardingFlow;
  private readonly errorBanner = createErrorBanner();
  private locale: Locale = "pt-BR";
  private wakeOpen = false;
  private editFoodOpen = false;
  private editDrinksOpen = false;
  private ageDraft = "";
  private profDraft = "";
  private manualDraft = "1800";
  private wakeDraft = "07:00";
  private sleepDraft = "23:00";
  private loadFailed = false;
  private initialized = false;
  private disposed = false;
  private lastStep: OnboardingStep | null = null;
  private healthFooterEl: HTMLElement | null = null;

  constructor(container: HTMLElement, store: SnapshotStore) {
    this.container = container;
    this.store = store;
    this.flow = new OnboardingFlow({
      ...defaultDeps,
      isAlive: () => this.isAlive(),
    });
  }

  dispose(): void {
    this.disposed = true;
    this.flow.dispose();
  }

  private isAlive(): boolean {
    return !this.disposed && this.container.isConnected;
  }

  private syncError(): void {
    const text =
      this.flow.validationMessage ??
      (this.flow.errorCode ? errorText(this.locale, this.flow.errorCode) : null);
    this.errorBanner.set(text, this.flow.validationMessage ? "validation" : this.flow.errorCode);
  }

  showExternalError(code: ErrorCode): void {
    if (!this.isAlive() || code === "cancelled") return;
    this.flow.errorCode = code;
    this.syncError();
  }

  onSnapshot(snap: Snapshot): void {
    this.updateLocale(snap.locale);
  }

  updateLocale(locale: Locale): void {
    if (locale === this.locale) return;
    this.locale = locale;
    if (this.initialized && this.isAlive()) this.render();
  }

  private runFlow(promise: Promise<unknown>, waitForCompletion = this.flow.pending): void {
    this.render();
    if (!waitForCompletion) return;
    void promise.then(() => {
      if (!this.isAlive()) return;
      this.render();
    });
  }

  async mount(): Promise<void> {
    if (this.store.snapshot) {
      this.locale = this.store.snapshot.locale;
    }
    this.loadFailed = false;
    this.flow.errorCode = null;
    this.render();
    try {
      const settings = await call("get_settings");
      if (!this.isAlive()) return;
      this.flow.profile = { ...settings.profile };
      this.flow.preferences = { ...settings.preferences };
      this.flow.tray = settings.tray;
      this.flow.notifications = settings.notifications;
      this.ageDraft = settings.profile.age !== null ? String(settings.profile.age) : "";
      this.profDraft =
        settings.profile.professionalMl !== null ? String(settings.profile.professionalMl) : "";
      this.wakeDraft = formatMinutes(settings.preferences.wakeMin);
      this.sleepDraft = formatMinutes(settings.preferences.sleepMin);
      if (settings.profile.heat === "moderate") this.flow.heatAnswer = "no";
      else if (settings.profile.heat === "hot") this.flow.heatAnswer = "yes";

      if (import.meta.env.DEV || import.meta.env.MODE === "mock") {
        await this.applyPreviewStep();
        if (!this.isAlive()) return;
      }
    } catch (err) {
      if (!this.isAlive()) return;
      this.flow.errorCode = toErrorCode(err);
      this.loadFailed = true;
    }
    this.initialized = true;
    this.render(null);
  }

  private async applyPreviewStep(): Promise<void> {
    const step = new URLSearchParams(window.location.search).get("step");
    if (!step) return;
    if (step === "breaks") {
      await this.flow.finishPassive();
    } else if (step === "health-checked") {
      this.flow.setBox(1, true);
      this.flow.step = "health";
    } else if (step === "passive") {
      this.flow.profile.screening = "yes";
      this.flow.step = "passive";
    } else if (step === "profile" || step === "estimate") {
      this.flow.profile = {
        ...this.flow.profile,
        screening: "no",
        age: 30,
        sex: "m",
        heat: "moderate",
        activity: "moderate",
      };
      this.ageDraft = "30";
      this.flow.heatAnswer = "no";
      setDeductionDraft(this.flow.drinksDraft, 0);
      if (step === "profile") this.flow.step = "profile";
      else await this.flow.proceedFromProfile();
    } else if (step === "manual") {
      this.flow.profile = {
        ...this.flow.profile,
        screening: "no",
        age: 30,
        sex: "m",
        heat: "hot",
        activity: "high",
      };
      this.ageDraft = "30";
      this.flow.heatAnswer = "yes";
      await this.flow.proceedFromProfile();
    }
  }

  private renderWakeSleepBlock(): HTMLElement {
    const loc = this.locale;
    return el(
      "div",
      { className: "rows" },
      createTimeRangeRows({
        toggleKey: "onb-wake-toggle",
        rowLabel: t(loc, "ui.onboarding.wakeSleepRow"),
        rangeText: t(loc, "ui.onboarding.wakeSleepRange", {
          wake: this.wakeDraft,
          sleep: this.sleepDraft,
        }),
        wakeId: "onb-wake",
        sleepId: "onb-sleep",
        wakeLabel: t(loc, "ui.onboarding.wakeTime"),
        sleepLabel: t(loc, "ui.onboarding.sleepTime"),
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
        onCommit: (w, s) => {
          this.runFlow(this.flow.saveWakeSleep(w, s).then(() => {
            if (!this.flow.errorCode) return;
            this.wakeDraft = formatMinutes(this.flow.preferences.wakeMin);
            this.sleepDraft = formatMinutes(this.flow.preferences.sleepMin);
          }), true);
        },
      }),
    );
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

  render(direction: "forward" | "back" | null = "forward"): void {
    if (!this.isAlive()) return;
    const loc = this.locale;
    if (this.loadFailed) {
      this.lastStep = null;
      this.healthFooterEl = null;
      const message =
        (this.flow.errorCode ? errorText(loc, this.flow.errorCode) : null) ??
        t(loc, "ui.error.internal");
      renderErrorShell(this.container, message, t(loc, "ui.common.retry"), () => void this.mount());
      return;
    }

    const savedFocus = captureFocus(this.container);
    const stepChanged = this.lastStep !== this.flow.step;
    const animateStep = this.initialized && this.lastStep !== null && stepChanged;
    this.lastStep = this.flow.step;
    this.healthFooterEl = null;

    clear(this.container);
    this.syncError();

    const shell = el("main", { className: "panel-shell" });
    const body = el("div", { className: "panel-body" }, [this.errorBanner.el]);
    const footer = el("div", { className: "panel-footer" });

    if (this.flow.step === "health") this.renderHealth(body, footer, loc);
    else if (this.flow.step === "passive") this.renderPassive(body, footer, loc);
    else if (this.flow.step === "profile") this.renderProfile(body, footer, loc);
    else if (this.flow.step === "estimate") this.renderEstimate(body, footer, loc);
    else if (this.flow.step === "breaks") this.renderBreaks(body, footer, loc);
    else if (this.flow.step === "notifNotice") this.renderNotifNotice(body, footer, loc);
    else this.renderManual(body, footer, loc);

    shell.append(body, footer);
    if (animateStep && direction) shell.dataset.stepEnter = direction;
    this.container.appendChild(shell);
    restoreViewFocus(this.container, shell, savedFocus, stepChanged && this.initialized);
  }

  private renderHealthFooter(footer: HTMLElement, loc: Locale): void {
    clear(footer);
    if (this.flow.anyBoxChecked()) {
      footer.appendChild(
        el("button", {
          className: "btn btn--primary btn--fill",
          text: t(loc, "ui.onboarding.continueNoCalc"),
          attrs: { type: "button", "data-focus-key": "health-continue-checked" },
          on: {
            click: () => {
              this.flow.proceedFromHealth("checked");
              this.render();
            },
          },
        }),
      );
      return;
    }
    footer.appendChild(
      el("div", { className: "actions-row" }, [
        el("button", {
          className: "btn btn--secondary",
          text: t(loc, "ui.onboarding.notSure"),
          attrs: { type: "button", "data-focus-key": "health-unsure" },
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
          attrs: { type: "button", "data-focus-key": "health-none" },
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

  private renderHealth(body: HTMLElement, footer: HTMLElement, loc: Locale): void {
    const checks = [1, 2, 3, 4, 5].map((num, idx) => {
      const id = `health-check-${num}`;
      const boxSpan = el("span", { className: "check-row__box", attrs: { "aria-hidden": "true" } }, [
        this.flow.healthBoxes[idx] ? createIcon("check", 14, 3) : false,
      ]);
      const input = el("input", {
        className: "check-row__input",
        attrs: { id, type: "checkbox" },
        on: {
          change: () => {
            // Update only the visual box and footer so the focused checkbox stays mounted.
            this.flow.setBox(idx, input.checked);
            clear(boxSpan);
            if (input.checked) boxSpan.appendChild(createIcon("check", 14, 3));
            if (this.healthFooterEl) this.renderHealthFooter(this.healthFooterEl, this.locale);
          },
        },
      });
      input.checked = Boolean(this.flow.healthBoxes[idx]);

      return el("label", { className: "check-row", attrs: { for: id } }, [
        input,
        boxSpan,
        el("span", { className: "check-row__text", text: t(loc, `ui.onboarding.healthCheck${num}`) }),
      ]);
    });

    this.healthFooterEl = footer;
    append(
      body,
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
    this.renderHealthFooter(footer, loc);
  }

  private renderPassive(body: HTMLElement, footer: HTMLElement, loc: Locale): void {
    const { field: profField } = createUnitField({
      id: "onb-professional-ml",
      value: this.profDraft,
      unit: t(loc, "ui.onboarding.professionalUnit"),
      min: "1",
      max: "10000",
      placeholder: t(loc, "ui.onboarding.professionalPlaceholder"),
      onInput: (val) => {
        this.profDraft = val;
        this.flow.validationMessage = null;
        this.syncError();
      },
    });

    append(
      body,
      el("h1", { className: "panel-title-lg", text: t(loc, "ui.onboarding.passiveTitle") }),
      el("p", { className: "panel-sub", text: t(loc, "ui.onboarding.passiveSub") }),
      el("div", { className: "gap-18" }),
      el("label", {
        className: "panel-section-label",
        text: t(loc, "ui.onboarding.professionalNoteLabel"),
        attrs: { for: "onb-professional-ml" },
      }),
      profField,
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
              this.flow.step = this.flow.profile.screening === "no" ? "profile" : "health";
              this.flow.validationMessage = null;
              this.render("back");
            },
          },
        }),
        el("button", {
          className: "btn btn--primary",
          text: t(loc, "ui.onboarding.continue"),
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
                  this.syncError();
                  return;
                }
                this.flow.profile = { ...this.flow.profile, professionalMl: parsed };
              }
              this.runFlow(this.flow.finishPassive());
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
    const { field: ageField } = createUnitField({
      id: "onb-age",
      value: this.ageDraft,
      unit: ageUnit,
      min: "1",
      max: "120",
      onInput: (val) => {
        this.ageDraft = val;
        const trimmed = val.trim();
        const parsed = Math.round(Number(trimmed));
        this.flow.profile = {
          ...this.flow.profile,
          age: trimmed === "" ? null : Number.isFinite(parsed) ? parsed : null,
        };
        this.flow.validationMessage = null;
        this.syncError();
      },
    });

    const sexValue: "f" | "m" | "skip" =
      this.flow.profile.sex === "f" ? "f" : this.flow.profile.sex === "m" ? "m" : "skip";
    const parsedDrinks = parseDeduction(this.flow.drinksDraft, this.flow.maxDeductionMl());
    const drinksMl = parsedDrinks.ok ? parsedDrinks.value : 0;
    const drinksValue: "0" | "300" | "600" =
      drinksMl >= 600 ? "600" : drinksMl >= 300 ? "300" : "0";

    append(
      body,
      el("h1", { className: "panel-title-lg", text: t(loc, "ui.onboarding.profileTitle") }),
      el("p", { className: "panel-sub", text: t(loc, "ui.onboarding.profileSub") }),
      el("div", { className: "gap-18" }),
      el("label", {
        className: "panel-section-label",
        text: t(loc, "ui.onboarding.ageLabel"),
        attrs: { for: "onb-age" },
      }),
      ageField,
      el("div", { className: "gap-16" }),
      el("p", { className: "panel-section-label", text: t(loc, "ui.onboarding.sexLabel") }),
      createSegmented({
        ariaLabel: t(loc, "ui.onboarding.sexLabel"),
        focusKey: "onboarding-sex",
        selected: sexValue,
        items: [
          { value: "f", label: t(loc, "ui.onboarding.sexFemale") },
          { value: "m", label: t(loc, "ui.onboarding.sexMale") },
          { value: "skip", label: t(loc, "ui.onboarding.sexSkip") },
        ],
        onSelect: (val) => {
          this.flow.profile = { ...this.flow.profile, sex: val === "skip" ? null : val };
          renderSegmentSelection(this.container, `onboarding-sex-${val}`, () => this.render());
        },
      }),
      el("div", { className: "gap-16" }),
      el("p", { className: "panel-section-label", text: t(loc, "ui.onboarding.otherDrinksLabel") }),
      createSegmented({
        ariaLabel: t(loc, "ui.onboarding.otherDrinksLabel"),
        focusKey: "onboarding-other-drinks",
        selected: drinksValue,
        items: [
          { value: "0", label: t(loc, "ui.onboarding.drinksNone") },
          { value: "300", label: t(loc, "ui.onboarding.drinksModerate") },
          { value: "600", label: t(loc, "ui.onboarding.drinksHigh") },
        ],
        onSelect: (val) => {
          setDeductionDraft(this.flow.drinksDraft, val);
          renderSegmentSelection(this.container, `onboarding-other-drinks-${val}`, () => this.render());
        },
      }),
      el("div", { className: "gap-16" }),
      el("p", { className: "panel-section-label", text: t(loc, "ui.onboarding.heatExerciseLabel") }),
      createSegmented({
        ariaLabel: t(loc, "ui.onboarding.heatExerciseLabel"),
        focusKey: "onboarding-heat-exercise",
        selected: this.flow.heatAnswer,
        items: [
          { value: "no", label: t(loc, "ui.onboarding.no") },
          { value: "yes", label: t(loc, "ui.onboarding.yes") },
        ],
        onSelect: (val) => {
          this.flow.setHeatExercise(val);
          renderSegmentSelection(this.container, `onboarding-heat-exercise-${val}`, () => this.render());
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
              this.render("back");
            },
          },
        }),
        el("button", {
          className: "btn btn--primary",
          text: t(loc, "ui.onboarding.continue"),
          attrs: { type: "button", "data-focus-key": "onb-continue", disabled: this.flow.pending || undefined },
          on: {
            click: () => {
              if (this.flow.pending) return;
              const trimmed = this.ageDraft.trim();
              if (trimmed !== "") {
                const parsed = Math.round(Number(trimmed));
                if (!Number.isFinite(parsed) || parsed < 1 || parsed > 120) {
                  this.flow.validationMessage = t(loc, "ui.onboarding.invalidAge");
                  this.syncError();
                  return;
                }
                this.flow.profile = { ...this.flow.profile, age: parsed };
              } else {
                this.flow.profile = { ...this.flow.profile, age: null };
              }
              this.runFlow(this.flow.proceedFromProfile());
            },
          },
        }),
      ]),
    );
  }

  private renderEstimate(body: HTMLElement, footer: HTMLElement, loc: Locale): void {
    const ev = this.flow.evaluation;
    const pureMl = ev?.pureMl ?? 0;
    const totalMl = this.flow.maxDeductionMl();
    const parsedFood = parseDeduction(this.flow.foodDraft, totalMl);
    const parsedDrinks = parseDeduction(this.flow.drinksDraft, totalMl);
    const foodValueText = parsedFood.ok
      ? t(loc, "ui.onboarding.minusMlValue", { ml: formatNumber(loc, parsedFood.value) })
      : "—";
    const drinksValueText = parsedDrinks.ok
      ? t(loc, "ui.onboarding.mlValue", { ml: formatNumber(loc, parsedDrinks.value) })
      : "—";

    const rows = el("div", { className: "rows" }, [
      el("div", { className: "row" }, [
        el("span", { className: "row__label", text: t(loc, "ui.onboarding.efsaRef") }),
        el("span", {
          className: "row__value row__value--plain",
          text: t(loc, "ui.onboarding.mlValue", { ml: formatNumber(loc, totalMl) }),
        }),
      ]),
      ...createDeductionRows({
        toggleKey: "onb-food-row",
        rowLabel: t(loc, "ui.onboarding.fromFood"),
        valueText: foodValueText,
        inputId: "onb-edit-food",
        draft: this.flow.foodDraft,
        ariaLabel: t(loc, "ui.onboarding.editFoodAria"),
        maxMl: totalMl,
        open: this.editFoodOpen,
        onToggle: () => {
          this.editFoodOpen = !this.editFoodOpen;
          this.render();
        },
        onInput: () => {
          if (this.flow.errorCode === "invalidInput") {
            this.flow.errorCode = null;
            this.syncError();
          }
        },
        onValidChange: () => {
          this.runFlow(this.flow.refreshEstimate());
        },
        onInvalidChange: () => {
          this.flow.errorCode = "invalidInput";
          this.syncError();
        },
      }),
      ...createDeductionRows({
        toggleKey: "onb-drinks-row",
        rowLabel: t(loc, "ui.onboarding.otherDrinksRow"),
        valueText: drinksValueText,
        inputId: "onb-edit-drinks",
        draft: this.flow.drinksDraft,
        ariaLabel: t(loc, "ui.onboarding.editDrinksAria"),
        maxMl: totalMl,
        open: this.editDrinksOpen,
        onToggle: () => {
          this.editDrinksOpen = !this.editDrinksOpen;
          this.render();
        },
        onInput: () => {
          if (this.flow.errorCode === "invalidInput") {
            this.flow.errorCode = null;
            this.syncError();
          }
        },
        onValidChange: () => {
          this.runFlow(this.flow.refreshEstimate());
        },
        onInvalidChange: () => {
          this.flow.errorCode = "invalidInput";
          this.syncError();
        },
      }),
    ]);

    append(
      body,
      el("h1", { className: "panel-title-lg", text: t(loc, "ui.onboarding.estimateTitle") }),
      el("div", { className: "gap-16" }),
      el("div", { className: "goal-display" }, [
        el("span", { className: "goal-display__num", text: pureMl > 0 ? formatNumber(loc, pureMl) : "—" }),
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
        text: pureMl > 0
          ? t(loc, "ui.onboarding.useGoalMl", { ml: formatNumber(loc, pureMl) })
          : t(loc, "ui.onboarding.useGoal"),
        attrs: { type: "button", "data-focus-key": "onb-use-estimate", disabled: this.flow.pending || pureMl <= 0 || undefined },
        on: { click: () => this.runFlow(this.flow.finishCalculated()) },
      }),
    );
    if (!ev && !this.flow.pending) {
      footer.append(
        el("button", {
          className: "btn btn--secondary btn--fill",
          text: t(loc, "ui.common.retry"),
          attrs: { type: "button", "data-focus-key": "onb-retry-estimate" },
          on: { click: () => void this.retryEstimate() },
        }),
      );
    }
    footer.append(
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

  private async retryEstimate(): Promise<void> {
    const refresh = this.flow.refreshEstimate();
    this.runFlow(refresh);
    await refresh;
    // The button goes away while the estimate loads and would take the focus with it.
    if (!this.isAlive() || document.activeElement !== document.body) return;
    this.container
      .querySelector<HTMLElement>('[data-focus-key="onb-retry-estimate"], [data-focus-key="onb-use-estimate"]:enabled')
      ?.focus();
  }

  private renderManual(body: HTMLElement, footer: HTMLElement, loc: Locale): void {
    const reason = this.flow.evaluation?.reason;
    const subText =
      reason && reason !== "ready" && reason !== "missingDrinks"
        ? msg(loc, `evaluation.${reason}`, t(loc, "ui.onboarding.manualSub"))
        : t(loc, "ui.onboarding.manualSub");

    const { field: goalField } = createUnitField({
      id: "onb-manual-goal",
      value: this.manualDraft,
      unit: t(loc, "ui.onboarding.mlPerDay"),
      min: "1",
      max: "10000",
      ariaLabel: t(loc, "ui.onboarding.manualTitle"),
      onInput: (val) => {
        this.manualDraft = val;
        this.flow.validationMessage = null;
        this.syncError();
      },
    });

    append(
      body,
      el("h1", { className: "panel-title-lg", text: t(loc, "ui.onboarding.manualTitle") }),
      el("p", { className: "panel-sub", text: subText }),
      el("div", { className: "gap-18" }),
      goalField,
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
              this.render("back");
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
                this.syncError();
                return;
              }
              this.runFlow(this.flow.finishManual(parsed));
            },
          },
        }),
      ]),
    );
  }

  private renderBreaks(body: HTMLElement, footer: HTMLElement, loc: Locale): void {
    const rows = el("div", { className: "rows" }, breakKinds.map((kind) => {
      const label = t(loc, `ui.breaks.onboarding.${kind}`);
      return el("div", { className: "row" }, [
        el("span", { className: "row__label", text: label }),
        createSwitch(this.flow.breakChoices[kind], label, (checked) => {
          this.flow.breakChoices[kind] = checked;
          this.render();
          this.container.querySelector(`[data-focus-key="onb-break-${kind}"]`)?.setAttribute("data-slide", "");
        }, `onb-break-${kind}`, this.flow.pending),
      ]);
    }));
    append(body,
      el("h1", { className: "panel-title-lg", text: t(loc, "ui.breaks.onboarding") }),
      el("p", { className: "panel-sub", text: t(loc, "ui.breaks.onboardingNote") }),
      rows,
      el("div", { className: "gap-16" }),
      el("p", { className: "note", text: t(loc, homeKey(this.flow.tray)) }),
      el("div", { className: "panel-spacer" }),
    );
    this.renderBreakStepFooter(footer, loc, () => this.flow.backFromBreaks(),
      () => this.runFlow(this.flow.finishBreaks()), "ui.onboarding.start");
  }

  private renderBreakStepFooter(footer: HTMLElement, loc: Locale, back: () => void, next: () => void, nextKey = "ui.onboarding.continue"): void {
    footer.append(el("div", { className: "actions-row" }, [
      el("button", {
        className: "btn btn--secondary",
        text: t(loc, "ui.onboarding.back"),
        attrs: { type: "button", disabled: this.flow.pending || undefined },
        on: { click: () => { back(); this.render("back"); } },
      }),
      el("button", {
        className: "btn btn--primary",
        text: t(loc, nextKey),
        attrs: { type: "button", disabled: this.flow.pending || undefined },
        on: { click: next },
      }),
    ]));
  }

  private renderNotifNotice(body: HTMLElement, footer: HTMLElement, loc: Locale): void {
    append(
      body,
      el("h1", { className: "panel-title-lg", text: t(loc, "ui.onboarding.notifDeniedTitle") }),
      el("p", { className: "panel-sub", text: t(loc, "ui.onboarding.notifDeniedBody") }),
      !this.flow.tray
        ? el("p", { className: "note", text: t(loc, "ui.onboarding.noTrayNote") })
        : false,
      el("div", { className: "panel-spacer" }),
    );

    this.renderBreakStepFooter(footer, loc, () => this.flow.backFromNotice(), () => {
      this.flow.continueFromNotice();
      this.render();
    });
  }
}
