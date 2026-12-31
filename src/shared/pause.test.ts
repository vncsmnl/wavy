// @vitest-environment jsdom
import { expect, it, vi } from "vitest";
import { pauseDeadline, pauseEditor } from "./pause";

it("uses local clock time and rolls a passed time into the next year", () => {
  const now = new Date(2026, 11, 31, 13, 30);
  expect(pauseDeadline("14:00", now)).toEqual({
    tomorrow: false, untilMs: new Date(2026, 11, 31, 14).getTime(),
  });
  expect(pauseDeadline("09:15", now)).toEqual({
    tomorrow: true, untilMs: new Date(2027, 0, 1, 9, 15).getTime(),
  });
  expect(pauseDeadline("24:01", now)).toBeNull();
});

it("shows tomorrow before committing a chosen pause", () => {
  const pause = vi.fn();
  const { form, show } = pauseEditor("en", pause);
  show();
  const input = form.querySelector("input")!;
  input.value = "00:00";
  input.dispatchEvent(new Event("input"));
  expect(form.textContent).toContain("Until tomorrow at 00:00");
  expect(pause).not.toHaveBeenCalled();
  form.dispatchEvent(new Event("submit"));
  expect(pause).toHaveBeenCalledWith({ untilMs: expect.any(Number) });
});

it("accepts short times before blur and uses the Portuguese action verb", () => {
  vi.useFakeTimers();
  try {
    vi.setSystemTime(new Date(2026, 11, 31, 10));
    const { form, input } = pauseEditor("pt-BR", vi.fn());
    for (const value of ["730", "7:30", "14"]) {
      input.value = value;
      input.dispatchEvent(new Event("input"));
      expect(form.querySelector("button")!.disabled).toBe(false);
      expect(form.textContent).toBe(value === "14" ? "Pausar" : "Até amanhã às 07:30");
    }
  } finally {
    vi.useRealTimers();
  }
});
