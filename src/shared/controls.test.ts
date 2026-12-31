import { describe, expect, it, vi } from "vitest";
import { createErrorBanner, createTimeInput, createUnitField } from "./fields";

it("animates a banner on a new key or after it was cleared", () => {
  const banner = createErrorBanner();
  const entering = () => banner.el.classList.contains("panel-message-enter");

  banner.set("Try again");
  expect(entering()).toBe(false);
  banner.set("Try again", "save");
  expect(entering()).toBe(true);
  banner.set("Tente novamente", "save");
  expect(entering()).toBe(false);
  banner.set("Try again", "import");
  expect(entering()).toBe(true);
  banner.set(null, null);
  expect(entering()).toBe(false);
  expect(banner.el.hidden).toBe(true);
  banner.set("Try again", "import");
  expect(entering()).toBe(true);
  expect(banner.el.getAttribute("role")).toBe("alert");
});

describe("unit field paste", () => {
  const paste = (input: HTMLInputElement, value: string) => {
    const event = new Event("paste", { cancelable: true });
    Object.defineProperty(event, "clipboardData", { value: { getData: () => value } });
    input.dispatchEvent(event);
    return event.defaultPrevented;
  };

  it.each([
    ["ml", " 300 ML ", "300"],
    ["kg", " 70 kg ", "70"],
    ["ml per day", " 300 ml ", "300"],
    ["ml/day", "300 ml/day", "300"],
  ])("cleans %s values without reinterpreting the separator", (unit, pasted, cleaned) => {
    const onInput = vi.fn();
    const onChange = vi.fn();
    const { input } = createUnitField({ id: "amount", value: "40", unit, onInput, onChange });
    expect(paste(input, pasted)).toBe(true);
    expect(input.value).toBe(cleaned);
    expect(onInput).toHaveBeenCalledWith(cleaned, input);
    expect(onChange).not.toHaveBeenCalled();
    input.dispatchEvent(new Event("blur"));
    expect(onChange).toHaveBeenCalledExactlyOnceWith(cleaned, input);
  });

  it.each(["1.500", "1.500 ml", "1,500 ml", "70 kg", " 300 ", "00\n"])("leaves %s to native handling", (pasted) => {
    const onInput = vi.fn();
    const { input } = createUnitField({ id: "amount", value: "40", unit: "ml", onInput });
    expect(paste(input, pasted)).toBe(false);
    expect(input.value).toBe("40");
    expect(onInput).not.toHaveBeenCalled();
  });

  it.each([false, true])("commits once on Enter when native change fires: %s", async (nativeChange) => {
    const onChange = vi.fn();
    const { input } = createUnitField({ id: "amount", value: "40", unit: "ml", onChange });
    expect(paste(input, "300 ml")).toBe(true);
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter" }));
    if (nativeChange) input.dispatchEvent(new Event("change"));
    await Promise.resolve();
    input.dispatchEvent(new Event("blur"));
    expect(onChange).toHaveBeenCalledExactlyOnceWith("300", input);
  });
});

describe("time field", () => {
  function field(value: string) {
    const input = createTimeInput("wake", value);
    document.body.replaceChildren(input);
    const changes: string[] = [];
    input.addEventListener("change", () => changes.push(input.value));
    input.focus();
    const type = (text: string): void => {
      input.value = "";
      for (const character of text) {
        input.value += character;
        input.setSelectionRange(input.value.length, input.value.length);
        input.dispatchEvent(new Event("input"));
      }
    };
    const press = (key: string): void => {
      input.dispatchEvent(new KeyboardEvent("keydown", { key, cancelable: true }));
    };
    const leave = async (): Promise<void> => {
      input.blur();
      await new Promise((resolve) => setTimeout(resolve));
    };
    return { input, changes, type, press, leave };
  }

  it.each([
    ["130", "01:30"], ["230", "02:30"], ["030", "00:30"], ["100", "01:00"],
    ["1300", "13:00"], ["0730", "07:30"], ["730", "07:30"], ["7", "07:00"],
  ])("accepts %s on blur", async (typed, expected) => {
    const { input, changes, type, leave } = field("09:00");
    type(typed);
    if (/^[012]\d{2}$/.test(typed)) expect(input.value).toBe(typed);
    await leave();
    expect(changes).toEqual([expected]);
  });

  it.each(["pointercancel", "blur", "pointermove"])("finishes a canceled press on %s", async (event) => {
    const { input, changes, type, leave } = field("09:00");
    type("730");
    window.dispatchEvent(new Event("pointerdown"));
    await leave();
    expect(input.value).toBe("07:30");
    expect(changes).toEqual([]);
    window.dispatchEvent(new MouseEvent(event, { buttons: 0 }));
    await new Promise((resolve) => setTimeout(resolve));
    expect(changes).toEqual(["07:30"]);
  });

  it("never asks for AM or PM and adds the colon while typing", async () => {
    const { input, changes, type, leave } = field("07:00");
    expect(input.type).toBe("text");
    type("1930");
    expect(input.value).toBe("19:30");
    expect(changes).toEqual([]);
    await leave();
    expect(changes).toEqual(["19:30"]);
    input.focus();
    type("6");
    await leave();
    expect(changes).toEqual(["19:30", "06:00"]);
  });

  it("gives the last time back when the entry is not a time", async () => {
    const { input, changes, type, leave } = field("07:00");
    type("2561");
    await leave();
    expect(input.value).toBe("07:00");
    expect(changes).toEqual([]);
  });

  it("changes the hour or the minutes with the arrow keys and saves once", async () => {
    const { input, changes, press, leave } = field("23:59");
    input.setSelectionRange(0, 0);
    press("ArrowUp");
    expect(input.value).toBe("00:59");
    input.setSelectionRange(4, 4);
    press("ArrowUp");
    expect(input.value).toBe("01:00");
    press("ArrowDown");
    expect(input.value).toBe("00:59");
    press("Enter");
    await leave();
    expect(changes).toEqual(["00:59"]);
  });
});
