import { describe, expect, it } from "vitest";
import en from "../locales/en/messages.json";
import pt from "../locales/pt-BR/messages.json";
import site from "../site/lang/pt-BR.json";
import html from "../site/index.html?raw";
import script from "../site/main.js?raw";

const keys = (pattern: RegExp): string[] => [...html.matchAll(pattern)].map((found) => found[1]!);

describe("site", () => {
  it("has every text in Portuguese", () => {
    const used = [...keys(/data-t="([^"]+)"/g), ...keys(/data-t-alt="([^"]+)"/g)];
    expect(used.length).toBeGreaterThan(40);
    expect(used.filter((key) => !(key in site))).toEqual([]);
  });

  it("quotes the reminders exactly as the app says them", () => {
    const english = Object.fromEntries(
      [...script.matchAll(/^\s+"(notice\.[^"]+)": ("(?:[^"\\]|\\.)*"),$/gm)].map(([, id, text]) => [id, JSON.parse(text!)]),
    );
    expect(Object.keys(english)).toHaveLength(9);
    expect(en).toMatchObject(english);
    expect(pt).toMatchObject(site.lines);
    expect(Object.keys(site.lines)).toEqual(Object.keys(english));
  });
});
