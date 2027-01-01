import { call } from "../shared/api";
import type { ErrorCode, Evaluation, FullSettings, GoalInput, Locale, Profile } from "../shared/contract";
import { append, createSegmented, el } from "../shared/dom";
import {
  createActionRow,
  createDeductionDraft,
  createDeductionRows,
  createSelectRow,
  createUnitField,
  parseDeduction,
  seedDeductionDraft,
  setDeductionDraft,
  validateDeductions,
  type DeductionDraft,
  type ErrorBanner,
} from "../shared/fields";
import { formatNumber, msg, plural, t, toErrorCode } from "../shared/i18n";
import type { SnapshotStore } from "../shared/store";
import { renderSegmentSelection } from "./segment-arrival";

/** What the form needs from the settings panel around it. */
export interface GoalHost {
  readonly container: HTMLElement;
  readonly store: SnapshotStore;
  readonly errorBanner: ErrorBanner;
  readonly locale: Locale;
  readonly pending: boolean;
  errorCode: ErrorCode | null;
  isAlive(): boolean;
  syncError(): void;
  render(): void;
  runTask(task: () => Promise<void>, opts?: { lock?: boolean }): void;
  /** Goes back to the main screen, with the new settings after a save. */
  closeGoal(saved?: FullSettings): void;
}

function parseOptionalInt(raw: string, min: number, max: number): { ok: true; value: number | null } | { ok: false } {
  const trimmed = raw.trim();
  if (trimmed === "") return { ok: true, value: null };
  if (!/^\d+$/.test(trimmed)) return { ok: false };
  const value = Number(trimmed);
  if (!Number.isSafeInteger(value) || value < min || value > max) return { ok: false };
  return { ok: true, value };
}

/** The "Goal and profile" screen. */
export class GoalForm {
  private readonly host: GoalHost;
  private draftProfile: Profile | null = null;
  private draftGoalMode: "calc" | "manual" = "manual";
  private draftManualMl = "";
  private draftAgeText = "";
  private draftProfText = "";
  private foodDraft: DeductionDraft = createDeductionDraft(null);
  private drinksDraft: DeductionDraft = createDeductionDraft(0);
  private lastTotalMl = 2500;
  private evalKey: string | null = null;
  private draftWeightText = "";
  private draftHeightText = "";
  private draftEval: Evaluation | null = null;
  private evalSeq = 0;
  private evalPending = false;
  private bodyOpen = false;
  private drinksOpen = false;
  private foodOpen = false;
  /** The reason on screen; undefined until the form is drawn, so the first one does not animate. */
  private shownEvalReason: Evaluation["reason"] | null | undefined;

  constructor(host: GoalHost) {
    this.host = host;
  }

  private makeEvalKey(profile: Profile, foodMl: number | null, drinksMl: number): string {
    return JSON.stringify([profile, foodMl, drinksMl]);
  }

  private maxDeductionMl(): number {
    return this.draftEval?.totalMl ?? this.lastTotalMl;
  }

  /** Drops every edit and starts again from what is saved. */
  reset({ profile, goal, evaluation }: FullSettings): void {
    this.draftProfile = { ...profile };
    // Absent or off goals open on Chosen by me with an empty field so profile edits keep them off.
    if (goal?.method === "efsa2010-v1") {
      this.draftGoalMode = "calc";
      this.draftManualMl = "";
    } else {
      this.draftGoalMode = "manual";
      this.draftManualMl =
        goal?.method === "manual" && goal.pureMl !== null ? String(goal.pureMl) : "";
    }
    this.draftAgeText = profile.age !== null ? String(profile.age) : "";
    this.draftProfText = profile.professionalMl !== null ? String(profile.professionalMl) : "";
    const initFood = goal?.foodMl ?? evaluation.foodMl;
    const initDrinks = goal?.drinksMl ?? evaluation.drinksMl ?? 0;
    this.foodDraft = createDeductionDraft(initFood);
    this.drinksDraft = createDeductionDraft(initDrinks);
    this.lastTotalMl = evaluation.totalMl ?? 2500;
    this.draftWeightText = profile.weightG !== null ? String(Math.round(profile.weightG / 1000)) : "";
    this.draftHeightText = profile.heightMm !== null ? String(Math.round(profile.heightMm / 10)) : "";
    this.draftEval = evaluation;
    this.evalKey =
      evaluation.pureMl !== null ? this.makeEvalKey(profile, initFood, initDrinks) : null;
    this.evalSeq += 1;
    this.evalPending = false;
    this.drinksOpen = false;
    this.foodOpen = false;
    this.shownEvalReason = undefined;
  }

  private isPassiveDraft(): boolean {
    const p = this.draftProfile;
    if (!p) return false;
    return p.screening === "yes" || p.screening === "unsure" || (p.age !== null && p.age < 18);
  }

  private async refreshDraftEval(): Promise<void> {
    if (!this.draftProfile) return;
    const seq = ++this.evalSeq;
    const maxMl = this.maxDeductionMl();
    const parsedFood = parseDeduction(this.foodDraft, maxMl);
    const parsedDrinks = parseDeduction(this.drinksDraft, maxMl);
    const reqFood = parsedFood.ok ? parsedFood.value : null;
    const reqDrinks = parsedDrinks.ok ? parsedDrinks.value : 0;
    const profileSnapshot = { ...this.draftProfile };
    // Clear previous estimate immediately so stale values are never shown or saved.
    this.draftEval = null;
    this.evalKey = null;
    this.evalPending = true;
    this.host.errorCode = null;
    this.host.render();
    try {
      const ev = await call("evaluate_profile", {
        profile: profileSnapshot,
        foodMl: reqFood,
        drinksMl: reqDrinks,
      });
      if (!this.host.isAlive() || seq !== this.evalSeq) return;
      this.draftEval = ev;
      if (ev.totalMl !== null) this.lastTotalMl = ev.totalMl;
      seedDeductionDraft(this.foodDraft, ev.foodMl);
      this.evalKey = ev.pureMl !== null ? this.makeEvalKey(profileSnapshot, reqFood, reqDrinks) : null;
      this.evalPending = false;
    } catch (err) {
      if (!this.host.isAlive() || seq !== this.evalSeq) return;
      this.host.errorCode = toErrorCode(err);
      this.evalPending = false;
    }
    this.host.render();
  }

  private saveGoalProfile(): void {
    if (!this.draftProfile || this.host.pending) return;
    const profile = { ...this.draftProfile };
    const ageParsed = parseOptionalInt(this.draftAgeText, 1, 120);
    const weightParsed = parseOptionalInt(this.draftWeightText, 20, 400);
    const heightParsed = parseOptionalInt(this.draftHeightText, 50, 260);
    const profParsed = parseOptionalInt(this.draftProfText, 1, 10_000);
    if (!ageParsed.ok || !weightParsed.ok || !heightParsed.ok || !profParsed.ok) {
      this.host.errorCode = "invalidInput";
      this.host.syncError();
      return;
    }
    profile.age = ageParsed.value;
    profile.weightG = weightParsed.value === null ? null : weightParsed.value * 1000;
    profile.heightMm = heightParsed.value === null ? null : heightParsed.value * 10;
    profile.professionalMl = profParsed.value;
    this.draftProfile = profile;

    let goal: GoalInput;
    let needsEval = false;
    if (this.isPassiveDraft()) {
      goal = { method: "off" };
    } else if (this.draftGoalMode === "calc") {
      if (this.evalPending) return;
      const valid = validateDeductions(this.foodDraft, this.drinksDraft, this.maxDeductionMl());
      if (!valid.ok) {
        this.host.errorCode = "invalidInput";
        this.host.syncError();
        return;
      }
      goal = {
        method: "efsa2010-v1",
        foodMl: valid.foodMl,
        drinksMl: valid.drinksMl,
      };
      const targetKey = this.makeEvalKey(profile, valid.foodMl, valid.drinksMl);
      needsEval = !this.draftEval || this.draftEval.pureMl === null || this.evalKey !== targetKey;
    } else {
      const trimmed = this.draftManualMl.trim();
      if (trimmed === "") {
        goal = { method: "off" };
      } else {
        const parsed = parseOptionalInt(trimmed, 1, 10_000);
        if (!parsed.ok || parsed.value === null) {
          this.host.errorCode = "invalidInput";
          this.host.syncError();
          return;
        }
        goal = { method: "manual", pureMl: parsed.value };
      }
    }

    this.host.runTask(
      async () => {
        if (needsEval && goal.method === "efsa2010-v1") {
          const ev = await call("evaluate_profile", {
            profile,
            foodMl: goal.foodMl,
            drinksMl: goal.drinksMl,
          });
          if (!this.host.isAlive()) return;
          this.draftEval = ev;
          if (ev.totalMl !== null) this.lastTotalMl = ev.totalMl;
          this.evalKey =
            ev.pureMl !== null ? this.makeEvalKey(profile, goal.foodMl, goal.drinksMl) : null;
          const recheck = validateDeductions(
            this.foodDraft,
            this.drinksDraft,
            this.maxDeductionMl(),
          );
          if (
            !recheck.ok ||
            recheck.foodMl !== goal.foodMl ||
            recheck.drinksMl !== goal.drinksMl ||
            ev.pureMl === null
          ) {
            if (!recheck.ok) this.host.errorCode = "invalidInput";
            return;
          }
        }
        const startGen = this.host.store.generation;
        const snap = await call("save_profile", { profile, goal });
        if (!this.host.isAlive()) return;
        this.host.store.applyMutationResult(snap, startGen);
        const updated = await call("get_settings");
        if (!this.host.isAlive()) return;
        this.host.closeGoal(updated);
      },
      { lock: true },
    );
  }

  private formatDrinksSummary(loc: Locale): string {
    const parsed = parseDeduction(this.drinksDraft, this.maxDeductionMl());
    if (!parsed.ok) return "—";
    if (parsed.value === 0) return t(loc, "ui.settings.drinksNone");
    if (parsed.value === 300) return t(loc, "ui.settings.drinksModerate");
    if (parsed.value === 600) return t(loc, "ui.settings.drinksHigh");
    return t(loc, "ui.settings.drinksExact", { ml: formatNumber(loc, parsed.value) });
  }

  render(shell: HTMLElement, loc: Locale): void {
    const profile = this.draftProfile!;
    const passive = this.isPassiveDraft();
    const totalMl = this.maxDeductionMl();
    const parsedFood = parseDeduction(this.foodDraft, totalMl);
    const parsedDrinks = parseDeduction(this.drinksDraft, totalMl);
    const foodSummary = parsedFood.ok
      ? t(loc, "ui.settings.foodMl", { ml: formatNumber(loc, parsedFood.value) })
      : "—";

    const body = el("div", { className: "panel-body" }, [
      this.host.errorBanner.el,
      el("h1", { className: "panel-title", text: t(loc, "ui.settings.goalTitle") }),
      el("div", { className: "gap-14" }),
    ]);

    let shownReason: Evaluation["reason"] | null = null;
    if (passive) {
      const { field: profField } = createUnitField({
        id: "set-prof-ml",
        value: this.draftProfText,
        unit: t(loc, "ui.settings.professionalUnit"),
        min: "1",
        max: "10000",
        placeholder: "—",
        onInput: (val) => {
          this.draftProfText = val;
          const trimmed = val.trim();
          profile.professionalMl = trimmed === "" ? null : Math.round(Number(trimmed));
        },
      });
      append(
        body,
        el("div", { className: "callout" }, [
          el("p", { className: "callout__text", text: t(loc, "ui.settings.passiveNotice") }),
        ]),
        el("div", { className: "gap-12" }),
        el("label", {
          className: "panel-section-label",
          text: t(loc, "ui.settings.professionalNote"),
          attrs: { for: "set-prof-ml" },
        }),
        profField,
        el("div", { className: "gap-6" }),
        el("p", { className: "note", text: t(loc, "ui.settings.professionalHint") }),
        el("div", { className: "gap-12" }),
      );
    } else {
      body.append(
        createSegmented({
          ariaLabel: t(loc, "ui.settings.goalModeLabel"),
          focusKey: "settings-goal-mode",
          selected: this.draftGoalMode,
          items: [
            { value: "calc", label: t(loc, "ui.settings.calcTab") },
            { value: "manual", label: t(loc, "ui.settings.manualTab") },
          ],
          onSelect: (mode) => {
            this.draftGoalMode = mode;
            renderSegmentSelection(this.host.container, `settings-goal-mode-${mode}`, () => {
              if (mode === "calc") void this.refreshDraftEval();
              else this.host.render();
            });
          },
        }),
        el("div", { className: "gap-14" }),
      );

      if (this.draftGoalMode === "calc") {
        const numText =
          !this.evalPending && this.draftEval?.pureMl !== null && this.draftEval?.pureMl !== undefined
            ? formatNumber(loc, this.draftEval.pureMl)
            : "—";
        const reasonNote =
          !this.evalPending &&
          this.draftEval &&
          this.draftEval.pureMl === null &&
          this.draftEval.reason !== "ready"
            ? msg(loc, `evaluation.${this.draftEval.reason}`)
            : null;
        append(
          body,
          el("div", { className: "goal-display" }, [
            el("span", { className: "goal-display__num", text: numText }),
            el("span", { className: "goal-display__unit", text: t(loc, "ui.settings.mlPerDay") }),
          ]),
          !this.evalPending &&
            this.draftEval?.totalMl !== null &&
            this.draftEval?.totalMl !== undefined &&
            this.draftEval?.foodMl !== null &&
            this.draftEval?.foodMl !== undefined
            ? el("p", {
                className: "note",
                text: t(loc, "ui.settings.efsaEstimateLabel", {
                  total: formatNumber(loc, this.draftEval.totalMl),
                  food: parsedFood.ok ? formatNumber(loc, parsedFood.value) : "—",
                  drinks: !parsedDrinks.ok
                    ? "—"
                    : parsedDrinks.value > 0
                      ? `−${formatNumber(loc, parsedDrinks.value)} ml`
                      : "0 ml",
                }),
              })
            : false,
          reasonNote
            ? el("p", {
                className: this.shownEvalReason === undefined || this.draftEval?.reason === this.shownEvalReason
                  ? "note settings-eval-reason"
                  : "note settings-eval-reason panel-message-enter",
                text: reasonNote,
              })
            : false,
          el("div", { className: "gap-8" }),
        );
        shownReason = reasonNote ? this.draftEval!.reason : null;
      } else {
        const { field: manualField } = createUnitField({
          id: "set-manual-ml",
          value: this.draftManualMl,
          unit: t(loc, "ui.settings.mlPerDay"),
          min: "1",
          max: "10000",
          placeholder: t(loc, "ui.settings.manualNoGoal"),
          ariaLabel: t(loc, "ui.settings.manualGoalLabel"),
          onInput: (val) => {
            this.draftManualMl = val;
          },
        });
        body.append(manualField, el("div", { className: "gap-8" }));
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
        value: this.draftAgeText,
      },
      on: {
        input: () => {
          this.draftAgeText = ageInput.value;
        },
        change: () => {
          this.draftAgeText = ageInput.value;
          const trimmed = ageInput.value.trim();
          profile.age = trimmed === "" ? null : Math.round(Number(trimmed));
          void this.refreshDraftEval();
        },
      },
    });
    ageInput.value = this.draftAgeText;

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
      createSelectRow({
        id: "set-sex",
        label: t(loc, "ui.settings.referenceSex"),
        options: [
          { value: "skip", label: t(loc, "ui.settings.sexSkip") },
          { value: "f", label: t(loc, "ui.settings.sexFemale") },
          { value: "m", label: t(loc, "ui.settings.sexMale") },
        ],
        selected: profile.sex ?? "skip",
        onChange: (val) => {
          profile.sex = val === "skip" ? null : val;
          void this.refreshDraftEval();
        },
      }),
      ...createDeductionRows({
        toggleKey: "set-drinks-toggle",
        rowLabel: t(loc, "ui.settings.otherDrinks"),
        valueText: this.formatDrinksSummary(loc),
        inputId: "set-drinks-ml",
        draft: this.drinksDraft,
        ariaLabel: t(loc, "ui.settings.drinksCustomLabel"),
        maxMl: totalMl,
        open: this.drinksOpen,
        onToggle: () => {
          this.drinksOpen = !this.drinksOpen;
          this.host.render();
        },
        presets: {
          ariaLabel: t(loc, "ui.settings.otherDrinks"),
          selected:
            parsedDrinks.ok &&
            (parsedDrinks.value === 0 || parsedDrinks.value === 300 || parsedDrinks.value === 600)
              ? String(parsedDrinks.value)
              : null,
          items: [
            { value: "0", label: t(loc, "ui.settings.drinksNone") },
            { value: "300", label: t(loc, "ui.settings.drinksModerate") },
            { value: "600", label: t(loc, "ui.settings.drinksHigh") },
          ],
          onSelect: (val) => {
            setDeductionDraft(this.drinksDraft, val);
            renderSegmentSelection(this.host.container, `set-drinks-ml-${val}`, () => {
              void this.refreshDraftEval();
            });
          },
        },
        onInput: () => {
          if (this.host.errorCode === "invalidInput") {
            this.host.errorCode = null;
            this.host.syncError();
          }
        },
        onValidChange: () => {
          void this.refreshDraftEval();
        },
        onInvalidChange: () => {
          this.host.errorCode = "invalidInput";
          this.host.syncError();
        },
      }),
    ]);

    if (!passive && this.draftGoalMode === "calc") {
      rows.append(
        ...createDeductionRows({
          toggleKey: "set-food-toggle",
          rowLabel: t(loc, "ui.settings.foodRow"),
          valueText: foodSummary,
          inputId: "set-food-ml",
          draft: this.foodDraft,
          ariaLabel: t(loc, "ui.onboarding.editFoodAria"),
          maxMl: totalMl,
          open: this.foodOpen,
          onToggle: () => {
            this.foodOpen = !this.foodOpen;
            this.host.render();
          },
          onInput: () => {
            if (this.host.errorCode === "invalidInput") {
              this.host.errorCode = null;
              this.host.syncError();
            }
          },
          onValidChange: () => {
            void this.refreshDraftEval();
          },
          onInvalidChange: () => {
            this.host.errorCode = "invalidInput";
            this.host.syncError();
          },
        }),
      );
    }

    rows.append(
      createSelectRow({
        id: "set-activity",
        label: t(loc, "ui.settings.activity"),
        options: [
          { value: "low", label: t(loc, "ui.settings.actLow") },
          { value: "moderate", label: t(loc, "ui.settings.actModerate") },
          { value: "high", label: t(loc, "ui.settings.actHigh") },
          { value: "unknown", label: t(loc, "ui.settings.actUnknown") },
        ],
        selected: profile.activity,
        onChange: (val) => {
          profile.activity = val;
          void this.refreshDraftEval();
        },
      }),
      createSelectRow({
        id: "set-heat",
        label: t(loc, "ui.settings.heat"),
        options: [
          { value: "moderate", label: t(loc, "ui.settings.heatModerate") },
          { value: "hot", label: t(loc, "ui.settings.heatHot") },
          { value: "cold", label: t(loc, "ui.settings.heatCold") },
          { value: "unknown", label: t(loc, "ui.settings.heatUnknown") },
        ],
        selected: profile.heat,
        onChange: (val) => {
          profile.heat = val;
          void this.refreshDraftEval();
        },
      }),
      createActionRow({
        label: t(loc, "ui.settings.weightHeight"),
        value:
          profile.weightG && profile.heightMm
            ? `${Math.round(profile.weightG / 1000)} kg · ${Math.round(profile.heightMm / 10)} cm`
            : t(loc, "ui.settings.optional"),
        focusKey: "set-body-toggle",
        expanded: this.bodyOpen,
        onClick: () => {
          this.bodyOpen = !this.bodyOpen;
          this.host.render();
        },
      }),
    );

    if (this.bodyOpen) {
      const weightInput = el("input", {
        className: "time-input",
        attrs: { id: "set-weight", type: "number", min: "20", max: "400", placeholder: "kg", value: this.draftWeightText },
        on: {
          input: () => {
            this.draftWeightText = weightInput.value;
          },
          change: () => {
            this.draftWeightText = weightInput.value;
            const trimmed = weightInput.value.trim();
            profile.weightG = trimmed === "" ? null : Math.round(Number(trimmed) * 1000);
          },
        },
      });
      weightInput.value = this.draftWeightText;

      const heightInput = el("input", {
        className: "time-input",
        attrs: { id: "set-height", type: "number", min: "50", max: "260", placeholder: "cm", value: this.draftHeightText },
        on: {
          input: () => {
            this.draftHeightText = heightInput.value;
          },
          change: () => {
            this.draftHeightText = heightInput.value;
            const trimmed = heightInput.value.trim();
            profile.heightMm = trimmed === "" ? null : Math.round(Number(trimmed) * 10);
          },
        },
      });
      heightInput.value = this.draftHeightText;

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

    const healthOptions: { value: "" | "no" | "yes" | "unsure"; label: string }[] = [
      ...(profile.screening === null
        ? [{ value: "" as const, label: t(loc, "ui.settings.healthNotAsked") }]
        : []),
      { value: "no", label: t(loc, "ui.settings.healthNone") },
      { value: "yes", label: t(loc, "ui.settings.healthYes") },
      { value: "unsure", label: t(loc, "ui.settings.healthUnsure") },
    ];
    rows.appendChild(
      createSelectRow({
        id: "set-health",
        label: t(loc, "ui.settings.health"),
        options: healthOptions,
        selected: profile.screening ?? "",
        onChange: (val) => {
          profile.screening = val === "" ? null : val;
          void this.refreshDraftEval();
        },
      }),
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

    const calcSaveBlocked =
      !passive &&
      this.draftGoalMode === "calc" &&
      (this.evalPending || !this.draftEval || this.draftEval.pureMl === null);

    const footer = el("div", { className: "panel-footer" }, [
      el("div", { className: "actions-row" }, [
        el("button", {
          className: "btn btn--secondary",
          text: t(loc, "ui.settings.cancel"),
          attrs: { type: "button", disabled: this.host.pending || undefined },
          on: {
            click: () => this.host.closeGoal(),
          },
        }),
        el("button", {
          className: "btn btn--primary",
          text: t(loc, "ui.settings.save"),
          attrs: { type: "button", disabled: this.host.pending || calcSaveBlocked || undefined },
          on: { click: () => this.saveGoalProfile() },
        }),
      ]),
    ]);

    this.shownEvalReason = shownReason;
    shell.append(body, footer);
  }
}
