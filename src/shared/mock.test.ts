import { describe, expect, it } from "vitest";
import type { Profile } from "./contract";
import { mockCall, mockOn } from "./mock";

function adult(overrides: Partial<Profile> = {}): Profile {
  return {
    age: 35,
    sex: "m",
    weightG: null,
    heightMm: null,
    activity: "moderate",
    heat: "moderate",
    screening: "no",
    professionalMl: null,
    ...overrides,
  };
}

describe("mock goal evaluation parity with crates/core/src/hydration.rs", () => {
  it("rounds remainders below 25 ml down to nothingLeft instead of raising them to 50 ml", async () => {
    // Female: total 2000 - food 400 - drinks 1590 = 10 ml remainder -> rounds to 0 -> nothingLeft.
    const tenMl = await mockCall("evaluate_profile", {
      profile: adult({ sex: "f" }),
      foodMl: null,
      drinksMl: 1590,
    });
    expect(tenMl).toEqual({
      status: "insufficient",
      reason: "nothingLeft",
      totalMl: 2000,
      foodMl: 400,
      drinksMl: 1590,
      pureMl: null,
      intervalMin: null,
    });

    // 24 ml remainder also rounds down to 0 -> nothingLeft.
    const twentyFourMl = await mockCall("evaluate_profile", {
      profile: adult({ sex: "f" }),
      foodMl: null,
      drinksMl: 1576,
    });
    expect(twentyFourMl.reason).toBe("nothingLeft");
    expect(twentyFourMl.pureMl).toBeNull();

    // Saving a zero-rounded estimate is rejected like Rust's resolve_goal.
    await expect(
      mockCall("save_profile", {
        profile: adult({ sex: "f" }),
        goal: { method: "efsa2010-v1", foodMl: 400, drinksMl: 1590 },
      }),
    ).rejects.toBe("invalidInput");
  });

  it("rounds a 25 ml remainder half-up to 50 ml", async () => {
    // Female: total 2000 - food 400 - drinks 1575 = 25 ml remainder -> rounds half-up to 50 ml.
    const twentyFiveMl = await mockCall("evaluate_profile", {
      profile: adult({ sex: "f" }),
      foodMl: null,
      drinksMl: 1575,
    });
    expect(twentyFiveMl).toEqual({
      status: "partial",
      reason: "ready",
      totalMl: 2000,
      foodMl: 400,
      drinksMl: 1575,
      pureMl: 50,
      intervalMin: 960,
    });
  });

  it("reports missingData for unknown activity and outsideReference for non-moderate activity or heat", async () => {
    const unknownActivity = await mockCall("evaluate_profile", {
      profile: adult({ activity: "unknown" }),
      foodMl: null,
      drinksMl: 0,
    });
    expect(unknownActivity).toEqual({
      status: "insufficient",
      reason: "missingData",
      totalMl: null,
      foodMl: null,
      drinksMl: null,
      pureMl: null,
      intervalMin: null,
    });

    const highActivity = await mockCall("evaluate_profile", {
      profile: adult({ activity: "high" }),
      foodMl: null,
      drinksMl: 0,
    });
    expect(highActivity.reason).toBe("outsideReference");

    const hotHeat = await mockCall("evaluate_profile", {
      profile: adult({ heat: "hot" }),
      foodMl: null,
      drinksMl: 0,
    });
    expect(hotHeat.reason).toBe("outsideReference");
  });

  it("matches documented EFSA cases and complete status when weight and height are present", async () => {
    const complete = await mockCall("evaluate_profile", {
      profile: adult({ sex: "f", weightG: 60_000, heightMm: 1650 }),
      foodMl: null,
      drinksMl: 525,
    });
    expect(complete).toEqual({
      status: "complete",
      reason: "ready",
      totalMl: 2000,
      foodMl: 400,
      drinksMl: 525,
      pureMl: 1100,
      intervalMin: 192,
    });
  });
});

it("opens the setup panel after an erase, as Rust does", async () => {
  const panels: string[] = [];
  const stop = await mockOn("wavy://panel", (panel) => panels.push(panel));
  const snap = await mockCall("erase_all", { confirmed: true });
  stop();
  expect(snap.onboarded).toBe(false);
  expect(panels).toEqual(["onboarding"]);
});
