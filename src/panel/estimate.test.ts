import { expect, it, vi } from "vitest";
import type { Evaluation } from "../shared/contract";
import { evaluation, profile } from "../shared/fixtures";
import { deferred } from "../shared/testing";
import { EstimateDraft } from "./estimate";

it.each(["answers", "fails"])("ignores a replaced request that %s late", async (end) => {
  const late = deferred<Evaluation>();
  const newer = { ...evaluation, pureMl: 1100 };
  const evaluate = vi.fn().mockReturnValueOnce(late.promise).mockResolvedValueOnce(newer);
  const draft = new EstimateDraft(evaluate);
  const first = draft.refresh(profile);
  await draft.refresh(profile);
  if (end === "answers") late.resolve(evaluation);
  else late.reject("internal");
  expect(await first).toBeNull();
  expect(draft.evaluation).toBe(newer);
});

it("drops the old estimate when a new one fails", async () => {
  const draft = new EstimateDraft(vi.fn().mockRejectedValue("internal"));
  draft.reset(profile, evaluation, 400, 300);
  expect(draft.isFor(profile, 400, 300)).toBe(true);
  await expect(draft.refresh(profile)).rejects.toBe("internal");
  expect(draft.evaluation).toBeNull();
  expect(draft.isFor(profile, 400, 300)).toBe(false);
  // The limit for the amounts stays, so they can still be edited.
  expect(draft.maxMl()).toBe(2000);
});

it("confirms amounts only when they still fit the new total", async () => {
  const evaluate = vi.fn().mockResolvedValueOnce(evaluation);
  const draft = new EstimateDraft(evaluate);
  draft.reset(profile, evaluation, 400, 300);
  expect(await draft.confirm(profile, 400, 300)).toBe(true);
  evaluate.mockResolvedValueOnce({ ...evaluation, pureMl: null });
  expect(await draft.confirm(profile, 400, 300)).toBe(false);
  evaluate.mockResolvedValueOnce({ ...evaluation, totalMl: 350 });
  await expect(draft.confirm(profile, 400, 300)).rejects.toBe("invalidInput");
});
