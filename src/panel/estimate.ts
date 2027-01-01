import type { Evaluation, Profile } from "../shared/contract";
import {
  createDeductionDraft,
  parseDeduction,
  seedDeductionDraft,
  validateDeductions,
  type ValidatedDeductions,
} from "../shared/fields";

type Evaluate = (profile: Profile, foodMl: number | null, drinksMl: number) => Promise<Evaluation>;

/** The estimate while a person edits it, in the setup and in the settings. */
export class EstimateDraft {
  food = createDeductionDraft(null);
  drinks = createDeductionDraft(0);
  evaluation: Evaluation | null = null;
  private lastTotalMl = 2500;
  private key: string | null = null;
  private seq = 0;
  private readonly evaluate: Evaluate;

  constructor(evaluate: Evaluate) {
    this.evaluate = evaluate;
  }

  /** Starts again from a saved estimate. A request still running no longer counts. */
  reset(profile: Profile, evaluation: Evaluation, foodMl: number | null, drinksMl: number): void {
    this.seq += 1;
    this.food = createDeductionDraft(foodMl);
    this.drinks = createDeductionDraft(drinksMl);
    this.lastTotalMl = 2500;
    this.accept(evaluation, profile, foodMl, drinksMl);
  }

  maxMl(): number {
    return this.evaluation?.totalMl ?? this.lastTotalMl;
  }

  validate(): ValidatedDeductions {
    return validateDeductions(this.food, this.drinks, this.maxMl());
  }

  /** Whether the estimate shown is the one for exactly these values. */
  isFor(profile: Profile, foodMl: number, drinksMl: number): boolean {
    return this.key === makeKey(profile, foodMl, drinksMl);
  }

  accept(evaluation: Evaluation, profile: Profile, foodMl: number | null, drinksMl: number): void {
    this.evaluation = evaluation;
    if (evaluation.totalMl !== null) this.lastTotalMl = evaluation.totalMl;
    this.key = evaluation.pureMl !== null ? makeKey(profile, foodMl, drinksMl) : null;
  }

  clear(): void {
    this.evaluation = null;
    this.key = null;
  }

  /** `null` when a newer request replaced this one, which then neither answers nor fails. */
  async request(
    profile: Profile,
    foodMl: number | null,
    drinksMl: number,
  ): Promise<Evaluation | null> {
    const seq = ++this.seq;
    const asked = { ...profile };
    try {
      const evaluation = await this.evaluate(asked, foodMl, drinksMl);
      if (seq !== this.seq) return null;
      this.accept(evaluation, asked, foodMl, drinksMl);
      return evaluation;
    } catch (err) {
      if (seq !== this.seq) return null;
      throw err;
    }
  }

  /** Estimates again after an edit. */
  async refresh(profile: Profile): Promise<Evaluation | null> {
    const maxMl = this.maxMl();
    const food = parseDeduction(this.food, maxMl);
    const drinks = parseDeduction(this.drinks, maxMl);
    // A failure must not leave the old estimate beside the new amount.
    this.clear();
    const evaluation = await this.request(
      profile,
      food.ok ? food.value : null,
      drinks.ok ? drinks.value : 0,
    );
    if (evaluation) seedDeductionDraft(this.food, evaluation.foodMl);
    return evaluation;
  }

  /** Estimates again before a save. False when the amounts can no longer be saved as they are. */
  async confirm(profile: Profile, foodMl: number, drinksMl: number): Promise<boolean> {
    this.accept(await this.evaluate(profile, foodMl, drinksMl), profile, foodMl, drinksMl);
    const again = this.validate();
    if (!again.ok) throw "invalidInput";
    return (
      again.foodMl === foodMl && again.drinksMl === drinksMl && this.evaluation?.pureMl !== null
    );
  }
}

function makeKey(profile: Profile, foodMl: number | null, drinksMl: number): string {
  return JSON.stringify([profile, foodMl, drinksMl]);
}
