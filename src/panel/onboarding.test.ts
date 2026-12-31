import { preferences as defaultPreferences } from "../shared/fixtures";
import { describe, expect, it, vi } from "vitest";
import type { Evaluation, GoalInput, Preferences, Profile, Snapshot } from "../shared/contract";
import { t } from "../shared/i18n";
import { homeKey, OnboardingFlow } from "./onboarding";

function makeSnap(): Snapshot {
  return {
    day: "2026-12-30",
    pureMl: 0,
    otherMl: 0,
    goalMl: null,
    mode: "noGoal",
    hold: null,
    nextMs: null,
    paused: null,
    level: 3,
    ignored: 0,
    messageId: "widget.noGoal.1",
    openNoticeId: null,
    waterDueNow: false,
    nextBreak: null,
    openBreak: null,
    intervalMin: 120,
    quickMl: 250,
    snoozeMin: 10,
    breakSound: false,
    availableUpdate: null,
    onboarded: true,
    locale: "en",
    theme: "system",
  };
}

function makeDeps(evalResult: Evaluation) {
  const saveProfile = vi.fn<(p: Profile, g: GoalInput) => Promise<Snapshot>>(async () => makeSnap());
  const requestNotifications = vi.fn(async () => "granted");
  const closeWindow = vi.fn(async () => null);
  const evaluateProfile = vi.fn(async () => evalResult);
  const savePreferences = vi.fn(async (_preferences: Preferences) => makeSnap());
  return {
    deps: { evaluateProfile, savePreferences, saveProfile, requestNotifications, closeWindow },
    saveProfile,
    savePreferences,
    requestNotifications,
    closeWindow,
    evaluateProfile,
  };
}

const readyEval: Evaluation = {
  status: "partial",
  reason: "ready",
  totalMl: 2500,
  foodMl: 500,
  drinksMl: 0,
  pureMl: 2000,
  intervalMin: 120,
};

const outsideEval: Evaluation = {
  status: "insufficient",
  reason: "outsideReference",
  totalMl: null,
  foodMl: null,
  drinksMl: null,
  pureMl: null,
  intervalMin: null,
};

describe("homeKey", () => {
  it.each([
    ["Mozilla/5.0 (Windows NT 10.0; Win64; x64)", true, "windows"],
    ["Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)", true, "mac"],
    ["Mozilla/5.0 (X11; Linux x86_64)", true, "tray"],
    ["Mozilla/5.0 (X11; Linux x86_64)", false, "menu"],
  ])("%s, tray %s", (userAgent, tray, name) => {
    const key = homeKey(tray, userAgent);
    expect(key).toBe(`ui.onboarding.home.${name}`);
    expect(t("en", key)).toContain("sign in");
    expect(t("pt-BR", key)).toContain("Ajustes");
  });
});

describe("OnboardingFlow", () => {
  it("maps any ticked screening box to yes without sending which box, and skips notifications", async () => {
    const h = makeHarness(readyEval);
    h.flow.setBox(2, true);
    h.flow.proceedFromHealth("checked");
    expect(h.flow.step).toBe("passive");
    expect(h.flow.profile.screening).toBe("yes");

    await h.flow.finishPassive();
    expect(h.flow.step).toBe("breaks");
    await h.flow.finishBreaks();
    expect(h.saveProfile).toHaveBeenCalledTimes(1);
    const [savedProfile, savedGoal] = h.saveProfile.mock.calls[0]!;
    expect(savedProfile.screening).toBe("yes");
    expect(Object.keys(savedProfile)).not.toContain("healthBoxes");
    expect(savedGoal).toEqual({ method: "off" });
    expect(h.requestNotifications).not.toHaveBeenCalled();
    expect(h.closeWindow).toHaveBeenCalledTimes(1);
  });

  it("routes unsure directly to passive", () => {
    const h = makeHarness(readyEval);
    h.flow.proceedFromHealth("unsure");
    expect(h.flow.step).toBe("passive");
    expect(h.flow.profile.screening).toBe("unsure");
  });

  it("routes typed age under 18 to the passive path", async () => {
    const h = makeHarness(readyEval);
    h.flow.proceedFromHealth("none");
    h.flow.profile = { ...h.flow.profile, age: 16, sex: "m" };
    await h.flow.proceedFromProfile();
    expect(h.flow.step).toBe("passive");
    expect(h.evaluateProfile).not.toHaveBeenCalled();
    await h.flow.finishPassive();
    expect(h.flow.step).toBe("breaks");
    expect(h.requestNotifications).not.toHaveBeenCalled();
    h.flow.breakChoices.move = true;
    await h.flow.finishBreaks();
    expect(h.requestNotifications).toHaveBeenCalledOnce();
    expect(h.savePreferences.mock.calls[0]?.[0].breaks.move.alert).toBe("notify");
  });

  it.each(["granted", "denied"] as const)("saves selected breaks with permission %s", async (permission) => {
    const h = makeHarness(outsideEval);
    h.requestNotifications.mockResolvedValue(permission);
    h.flow.step = "manual";
    await h.flow.finishManual(1800);
    if (permission === "denied") {
      expect(h.flow.step).toBe("notifNotice");
      h.flow.continueFromNotice();
    }
    expect(h.flow.breakChoices).toEqual({ eyes: false, posture: false, move: false });
    h.flow.breakChoices.eyes = true;
    h.flow.backFromBreaks();
    expect(h.flow.step).toBe(permission === "denied" ? "notifNotice" : "manual");
    if (permission === "denied") h.flow.continueFromNotice();
    else await h.flow.finishManual(1800);
    await h.flow.finishBreaks();
    expect(h.savePreferences).toHaveBeenCalledWith({
      ...defaultPreferences,
      breaks: {
        ...defaultPreferences.breaks,
        eyes: { ...defaultPreferences.breaks.eyes, alert: permission === "granted" ? "notify" : "quiet" },
      },
    });
  });

  it("maps strong heat or exercise Yes to hot/high and manual goal", async () => {
    const h = makeHarness(outsideEval);
    h.flow.proceedFromHealth("none");
    h.flow.profile = { ...h.flow.profile, age: 28, sex: "f" };
    h.flow.setHeatExercise("yes");
    expect(h.flow.profile.heat).toBe("hot");
    expect(h.flow.profile.activity).toBe("high");

    await h.flow.proceedFromProfile();
    expect(h.flow.step).toBe("manual");

    await h.flow.finishManual(1800);
    expect(h.flow.step).toBe("breaks");
    await h.flow.finishBreaks();
    expect(h.saveProfile).toHaveBeenCalledWith(h.flow.profile, { method: "manual", pureMl: 1800 });
    expect(h.requestNotifications).toHaveBeenCalledTimes(1);
    expect(h.closeWindow).toHaveBeenCalledTimes(1);
  });

  it("completes the calculated estimate path and requests notifications", async () => {
    const h = makeHarness(readyEval);
    h.flow.proceedFromHealth("none");
    h.flow.profile = { ...h.flow.profile, age: 30, sex: "m" };
    h.flow.setHeatExercise("no");
    expect(h.flow.profile.heat).toBe("moderate");
    expect(h.flow.profile.activity).toBe("moderate");

    await h.flow.proceedFromProfile();
    expect(h.flow.step).toBe("estimate");

    await h.flow.finishCalculated();
    expect(h.flow.step).toBe("breaks");
    await h.flow.finishBreaks();
    expect(h.saveProfile).toHaveBeenCalledWith(h.flow.profile, {
      method: "efsa2010-v1",
      foodMl: 500,
      drinksMl: 0,
    });
    expect(h.requestNotifications).toHaveBeenCalledTimes(1);
    expect(h.closeWindow).toHaveBeenCalledTimes(1);
  });
});

function makeHarness(evalResult: Evaluation) {
  const { deps, ...spies } = makeDeps(evalResult);
  const flow = new OnboardingFlow(deps);
  return { flow, ...spies };
}
