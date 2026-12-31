import type { Locale } from "./contract";
import { el } from "./dom";
import { createTimeInput } from "./fields";
import { parseTimeInput, readTyped, t } from "./i18n";

export function pauseDeadline(value: string, now = new Date()) {
  const minutes = parseTimeInput(value);
  if (minutes === null) return null;
  const target = new Date(now);
  target.setHours(0, minutes, 0, 0);
  const tomorrow = target <= now;
  if (tomorrow) target.setDate(target.getDate() + 1);
  if (target.getHours() * 60 + target.getMinutes() !== minutes ||
      target.getTime() - now.getTime() > 86_400_000) return null;
  return { untilMs: target.getTime(), tomorrow };
}

export function pauseEditor(locale: Locale, pause: (value: { untilMs: number }) => void, value = "") {
  const input = createTimeInput("pause-time", value);
  input.setAttribute("aria-label", t(locale, "ui.settings.untilLabel"));
  input.dataset.focusKey = "pause-time";
  const button = el("button", { className: "btn btn--primary", attrs: { type: "submit" } });
  const update = () => {
    const time = readTyped(input.value) ?? "";
    const deadline = pauseDeadline(time);
    button.disabled = !deadline;
    button.textContent = deadline?.tomorrow
      ? t(locale, "ui.settings.tomorrowAt", { time })
      : t(locale, "ui.widget.pause");
    return deadline;
  };
  input.addEventListener("input", update);
  input.addEventListener("change", update);
  input.addEventListener("blur", update);
  update();
  const form = el("form", { className: "pause-editor" }, [input, button]);
  form.hidden = true;
  form.addEventListener("submit", (event) => {
    event.preventDefault();
    const label = button.textContent;
    const deadline = update();
    if (deadline && label === button.textContent) pause({ untilMs: deadline.untilMs });
  });
  return { form, input, show() { form.hidden = false; input.focus(); } };
}
