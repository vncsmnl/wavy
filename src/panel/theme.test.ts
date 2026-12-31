import { preferences as defaultPreferences } from "../shared/fixtures";
import { describe, expect, it, vi } from "vitest";
import type { Preferences, Snapshot } from "../shared/contract";
import base from "../styles/base.css?raw";
import panel from "../styles/panel.css?raw";
import widget from "../styles/widget.css?raw";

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

let preferences: Preferences = {
  ...defaultPreferences,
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
  it("keeps animated water digits out of the accessibility tree and gives them a contrast backplate", () => {
    expect(widget).toMatch(/\.widget-amount\[data-digits\]::before\s*\{[^}]*content: attr\(data-digits\) \/ "";/);
    const contrast = widget.slice(widget.lastIndexOf("@media (forced-colors: active)"));
    expect(contrast).toMatch(/\.widget-amount\[data-digits\]::before\s*\{\s*color: CanvasText;\s*background: Canvas;/);
  });

  it("distinguishes an unselected today from below-goal and selected dates in forced colors", () => {
    const contrast = panel.slice(panel.lastIndexOf("@media (forced-colors: active)"), panel.indexOf(".reminder-body"));
    expect(contrast).toMatch(/\.cal-day\.is-today:not\(\.is-selected\)\s*\{\s*border: 2px dashed CanvasText;/);
    expect(contrast).toMatch(/\.cal-day\.is-today\.is-met:not\(\.is-selected\)\s*\{\s*border-color: HighlightText;/);
    expect(contrast).toMatch(/\.cal-day\.is-today\.is-selected\s*\{\s*border-style: double;/);
  });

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

  // jsdom does not evaluate media queries, so this reads where each block sits instead.
  it("keeps the fallback tokens equal to the light ones, under a dark system", () => {
    const css = base.replace(/\r/g, "");
    // The declarations of the rule `selector` that opens `@media query`, and where it starts.
    const block = (query: string, selector: string) => {
      const head = `@media ${query} {\n  ${selector} {\n`;
      const at = css.indexOf(head);
      expect(at, head).toBeGreaterThan(-1);
      return { at, tokens: css.slice(at + head.length).split("}")[0]!.trim() };
    };
    const light = "(prefers-color-scheme: light)";
    const dark = "(prefers-color-scheme: dark)";
    const more = "(prefers-contrast: more) and ";
    // `:where` adds no specificity, so the contrast rules that follow still win.
    const fallback = ':root:where([data-theme="light"])';

    const palette = block(light, ":root");
    expect(palette.tokens).toContain("color-scheme: light;");
    expect(block(dark, fallback).tokens).toBe(palette.tokens);

    const contrast = block(more + light, ":root");
    const contrastFallback = block(more + dark, fallback);
    expect(contrastFallback.tokens).toBe(contrast.tokens);
    expect(contrastFallback.at).toBeGreaterThan(css.indexOf("@media (prefers-contrast: more) {"));
  });

  it("avoids light-dark() and keeps the pour drop token in dark and light palettes", () => {
    expect(base).not.toContain("light-dark(");
    expect(panel).not.toContain("light-dark(");
    expect(widget).not.toContain("light-dark(");
    expect(widget).toMatch(/\.pour\s*\{[^}]*color:\s*var\(--pour\);/);

    const css = base.replace(/\r/g, "");
    const darkRoot = css.slice(css.indexOf(":root {"), css.indexOf("}", css.indexOf(":root {")));
    expect(darkRoot).toContain("--pour: #70cfff;");
    const lightHead = "@media (prefers-color-scheme: light) {\n  :root {\n";
    const lightRoot = css.slice(css.indexOf(lightHead) + lightHead.length).split("}")[0]!;
    expect(lightRoot).toContain("--pour: #12628e;");
  });

  it("keeps .reminder-try at least 32 px tall via .btn--link", () => {
    expect(base).toMatch(/\.btn--link\s*\{[^}]*min-height:\s*2rem;/);
    const tryBlock = panel.slice(panel.indexOf(".reminder-try {")).split("}")[0]!;
    expect(tryBlock).not.toMatch(/min-height:/);
  });
});
