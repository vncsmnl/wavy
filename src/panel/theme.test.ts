import { describe, expect, it, vi } from "vitest";
import type { Preferences, Snapshot } from "../shared/contract";
import base from "../styles/base.css?raw";

const mockCall = vi.fn();

vi.mock("../shared/api", () => ({
  call: (...args: unknown[]) => mockCall(...args),
  on: async () => () => {},
}));

import { SnapshotStore } from "../shared/store";
import { SettingsView } from "./settings";

const snapshot: Snapshot = {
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
  quickMl: 250,
  snoozeMin: 10,
  onboarded: true,
  locale: "en",
  theme: "system",
};

let preferences: Preferences = {
  wakeMin: 420,
  sleepMin: 1380,
  quickMl: 250,
  snoozeMin: 10,
  initialLevel: 3,
  sound: true,
  language: "en",
  theme: "system",
};

describe("appearance", () => {
  it("saves the choice, keeps the focus on it and tells the stylesheet", async () => {
    mockCall.mockImplementation(async (name: string, args?: { preferences: Preferences }) => {
      if (name === "save_preferences") {
        preferences = args!.preferences;
        return { ...snapshot, theme: preferences.theme };
      }
      if (name === "get_settings") {
        return {
          preferences,
          profile: {
            age: null,
            sex: null,
            weightG: null,
            heightMm: null,
            activity: "moderate",
            heat: "unknown",
            screening: null,
            professionalMl: null,
          },
          goal: null,
          evaluation: {
            status: "insufficient",
            reason: "notAsked",
            totalMl: null,
            foodMl: null,
            drinksMl: null,
            pureMl: null,
            intervalMin: null,
          },
          autostart: false,
          notifications: "granted",
          tray: true,
          version: "0.1.0",
        };
      }
      return null;
    });
    document.body.innerHTML = `<div id="app"></div><div id="live"></div>`;
    const app = document.getElementById("app")!;
    const store = new SnapshotStore({
      getSnapshot: async () => snapshot,
      subscribe: async () => () => {},
    });
    await store.start();
    await new SettingsView(app, store).mount();

    const light = app.querySelector<HTMLButtonElement>('[data-focus-key="settings-theme-light"]')!;
    light.focus();
    light.click();
    await vi.waitFor(() => {
      const checked = app.querySelector('[data-focus-key="settings-theme-light"]')!;
      expect(checked.getAttribute("aria-checked")).toBe("true");
      expect(document.activeElement).toBe(checked);
    });
    expect(mockCall).toHaveBeenCalledWith("save_preferences", {
      preferences: { ...preferences, theme: "light" },
    });
    expect(document.documentElement.dataset["theme"]).toBe("light");
  });

  it("gives the fallback block the same light tokens as the media query", () => {
    // The declarations of the first `:root` rule that follows `from`.
    const tokens = (from: string) =>
      base
        .slice(base.indexOf(":root", base.indexOf(from)))
        .split(/[{}]/)[1]!
        .split("\n")
        .map((line) => line.trim())
        .filter(Boolean);
    const media = tokens("@media (prefers-color-scheme: light)");
    expect(media).toContain("color-scheme: light;");
    expect(tokens(':root[data-theme="light"]')).toEqual(media);
  });
});
