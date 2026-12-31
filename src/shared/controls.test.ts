import { describe, expect, it, vi } from "vitest";
import { createErrorBanner, createUnitField } from "./fields";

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
