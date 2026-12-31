import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { Swell } from "./swell";

let frames: FrameRequestCallback[] = [];
const run = (now: number): void => {
  for (const frame of frames.splice(0)) frame(now);
};

beforeEach(() => {
  frames = [];
  vi.stubGlobal("requestAnimationFrame", (frame: FrameRequestCallback) => frames.push(frame));
  vi.stubGlobal("cancelAnimationFrame", () => { frames = []; });
  vi.stubGlobal("DOMMatrix", class { m41 = 0; });
});
afterEach(() => vi.unstubAllGlobals());

function makeLevel(): HTMLElement {
  const level = document.createElement("div");
  level.innerHTML = '<svg class="water__wave--back"><path d="back"/></svg><svg class="water__wave--front"><path d="front"/></svg>';
  return level;
}

it("raises the middle before the edges and then rests at the new level", () => {
  const level = makeLevel();
  const swell = new Swell(level);
  swell.rise(100, 70, null);
  run(0);
  run(700);
  expect(swell.surface).toBeLessThan(75);
  const heights = swell.cancel()!;
  expect(heights[0]).toBeGreaterThan(90);

  swell.rise(heights, 70, null);
  run(0);
  // A second glass goes on from the shape the first one left.
  expect(Math.abs(swell.surface! - heights[35]!)).toBeLessThan(2);
  run(5000);
  expect(swell.surface).toBeNull();
  expect(level.style.transform).toBe("");
  expect([...level.querySelectorAll("path")].map((path) => path.getAttribute("d"))).toEqual(["back", "front"]);
});
