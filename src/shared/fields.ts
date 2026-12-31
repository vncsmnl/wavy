import {
  append,
  clear,
  createSegmented,
  el,
  restoreFocus,
  type SavedFocus,
  type SegmentedItem,
} from "./dom";
import { createIcon } from "./icons";
import { parseTimeInput } from "./i18n";

export interface DeductionDraft {
  raw: string | null;
}

export type DeductionParse =
  | { ok: true; value: number }
  | { ok: false; reason: "unset" | "empty" | "invalid" };

export type ValidatedDeductions =
  | { ok: true; foodMl: number; drinksMl: number }
  | { ok: false; reason: "unset" | "empty" | "invalid" };

export function createDeductionDraft(initial: number | null): DeductionDraft {
  return { raw: initial === null ? null : String(initial) };
}

/** Populate only an uninitialized draft; never overwrite "" or an active edit. */
export function seedDeductionDraft(draft: DeductionDraft, value: number | null): void {
  if (draft.raw === null && value !== null) {
    draft.raw = String(value);
  }
}

export function setDeductionDraft(draft: DeductionDraft, value: string | number | null): void {
  draft.raw = value === null ? null : String(value);
}

export function readDeductionText(draft: DeductionDraft): string {
  return draft.raw ?? "";
}

export function parseDeduction(draft: DeductionDraft, maxMl: number): DeductionParse {
  if (draft.raw === null) return { ok: false, reason: "unset" };
  const trimmed = draft.raw.trim();
  if (trimmed === "") return { ok: false, reason: "empty" };
  if (!/^\d+$/.test(trimmed)) return { ok: false, reason: "invalid" };
  const value = Number(trimmed);
  if (!Number.isSafeInteger(value) || value < 0 || value > maxMl) {
    return { ok: false, reason: "invalid" };
  }
  return { ok: true, value };
}

export function validateDeductions(
  food: DeductionDraft,
  drinks: DeductionDraft,
  maxMl: number,
): ValidatedDeductions {
  const f = parseDeduction(food, maxMl);
  if (!f.ok) return f;
  const d = parseDeduction(drinks, maxMl);
  if (!d.ok) return d;
  return { ok: true, foodMl: f.value, drinksMl: d.value };
}

export interface ErrorBanner {
  readonly el: HTMLParagraphElement;
  set(text: string | null, key?: string | null): void;
}

/** Persistent error box updated in place so incoming faults never rebuild forms. */
export function createErrorBanner(): ErrorBanner {
  const node = el("p", { className: "panel-error-box", attrs: { hidden: true } });
  let previousKey: string | null = null;
  return {
    el: node,
    set(text: string | null, key?: string | null): void {
      const entering = Boolean(text) && key !== undefined && key !== previousKey;
      if (entering && node.classList.contains("panel-message-enter")) {
        node.classList.remove("panel-message-enter");
        // Let consecutive errors restart the same CSS animation.
        void node.offsetWidth;
      }
      node.classList.toggle("panel-message-enter", entering);
      previousKey = text ? key ?? null : null;
      if (text) {
        node.textContent = text;
        node.hidden = false;
        node.setAttribute("role", "alert");
      } else {
        node.textContent = "";
        node.hidden = true;
        node.removeAttribute("role");
      }
    },
  };
}

export function renderErrorShell(
  container: HTMLElement,
  message: string,
  retryLabel: string,
  onRetry: () => void,
): void {
  clear(container);
  container.appendChild(
    el("main", { className: "panel-shell" }, [
      el("div", { className: "panel-body" }, [
        el("p", { className: "panel-error-box", text: message, attrs: { role: "alert" } }),
        el("div", { className: "panel-spacer" }),
      ]),
      el("div", { className: "panel-footer" }, [
        el("button", {
          className: "btn btn--primary btn--fill",
          text: retryLabel,
          attrs: { type: "button" },
          on: { click: onRetry },
        }),
      ]),
    ]),
  );
}

export function restoreViewFocus(
  container: HTMLElement,
  shell: HTMLElement,
  savedFocus: SavedFocus | null,
  focusHeading: boolean,
): void {
  if (focusHeading) {
    const heading = shell.querySelector<HTMLElement>("h1");
    if (heading) {
      heading.tabIndex = -1;
      heading.focus();
      return;
    }
  }
  restoreFocus(container, savedFocus);
}

export interface UnitFieldOptions {
  id: string;
  value: string;
  unit: string;
  ariaLabel?: string;
  min?: string;
  max?: string;
  step?: string;
  placeholder?: string;
  onInput?: (value: string, input: HTMLInputElement) => void;
  onChange?: (value: string, input: HTMLInputElement) => void;
}

export function createUnitField(opts: UnitFieldOptions): {
  field: HTMLDivElement;
  input: HTMLInputElement;
} {
  let pendingPaste = false;
  const commitPaste = (): void => {
    if (pendingPaste) input.dispatchEvent(new Event("change", { bubbles: true }));
  };
  const input = el("input", {
    className: "field__input",
    attrs: {
      id: opts.id,
      type: "number",
      inputmode: "numeric",
      min: opts.min,
      max: opts.max,
      step: opts.step,
      placeholder: opts.placeholder,
      value: opts.value,
      "aria-label": opts.ariaLabel,
    },
    on: {
      paste: (event) => {
        const raw = event.clipboardData?.getData("text/plain");
        if (!raw) return;
        let cleaned = raw.trim();
        const unit = opts.unit.trim().toLowerCase();
        if (unit && cleaned.toLowerCase().endsWith(unit)) {
          cleaned = cleaned.slice(0, -unit.length).trimEnd();
        } else if (/^ml[\s/]/.test(unit) && cleaned.toLowerCase().endsWith("ml")) {
          cleaned = cleaned.slice(0, -2).trimEnd();
        } else {
          return;
        }
        if (!/^\d+$/.test(cleaned)) return;
        event.preventDefault();
        if (input.value === cleaned) return;
        input.value = cleaned;
        pendingPaste = true;
        input.dispatchEvent(new Event("input", { bubbles: true }));
      },
      blur: commitPaste,
      keydown: (event) => {
        if (event.key === "Enter" && !event.isComposing && pendingPaste) queueMicrotask(commitPaste);
      },
      input: opts.onInput ? () => opts.onInput!(input.value, input) : undefined,
      change: () => {
        pendingPaste = false;
        opts.onChange?.(input.value, input);
      },
    },
  });
  input.value = opts.value;
  const field = el("div", { className: "field" }, [
    input,
    el("span", { className: "field__unit", text: opts.unit }),
  ]);
  return { field, input };
}

export interface ActionRowOptions {
  label: string;
  value?: string;
  focusKey?: string;
  expanded?: boolean;
  disabled?: boolean;
  chevron?: boolean;
  onClick: () => void;
}

export function createActionRow(opts: ActionRowOptions): HTMLButtonElement {
  const hasValue = opts.value !== undefined || opts.chevron !== false;
  return el(
    "button",
    {
      className: "row row--button",
      attrs: {
        type: "button",
        "data-focus-key": opts.focusKey,
        "aria-expanded": opts.expanded !== undefined ? String(opts.expanded) : undefined,
        disabled: opts.disabled || undefined,
      },
      on: { click: opts.onClick },
    },
    [
      el("span", { className: "row__label", text: opts.label }),
      hasValue
        ? el("span", { className: "row__value" }, [
            opts.value ?? false,
            opts.chevron !== false ? createIcon("chev", 14, 2) : false,
          ])
        : false,
    ],
  );
}

export interface SelectRowOptions<T extends string> {
  id: string;
  label: string;
  options: { value: T; label: string }[];
  selected: T;
  onChange: (value: T) => void;
}

export function createSelectRow<T extends string>(opts: SelectRowOptions<T>): HTMLDivElement {
  const select = el("select", {
    className: "row-select",
    attrs: { id: opts.id, "aria-label": opts.label },
    on: { change: () => opts.onChange(select.value as T) },
  });
  for (const opt of opts.options) {
    const option = el("option", { text: opt.label, attrs: { value: opt.value } });
    option.selected = opt.value === opts.selected;
    select.appendChild(option);
  }
  return el("div", { className: "row" }, [
    el("label", { className: "row__label", text: opts.label, attrs: { for: opts.id } }),
    el("span", { className: "row-inline-value" }, [select, createIcon("chev", 14, 2)]),
  ]);
}

export interface TimeRangeRowsOptions {
  toggleKey: string;
  rowLabel: string;
  rangeText: string;
  wakeId: string;
  sleepId: string;
  wakeLabel: string;
  sleepLabel: string;
  wakeValue: string;
  sleepValue: string;
  open: boolean;
  onToggle: () => void;
  onDraftChange?: (wake: string, sleep: string) => void;
  onCommit: (wakeMin: number, sleepMin: number) => void;
}

export function createTimeRangeRows(opts: TimeRangeRowsOptions): HTMLElement[] {
  const toggleRow = createActionRow({
    label: opts.rowLabel,
    value: opts.rangeText,
    focusKey: opts.toggleKey,
    expanded: opts.open,
    onClick: opts.onToggle,
  });
  if (!opts.open) return [toggleRow];

  const wakeInput = el("input", {
    className: "time-input",
    attrs: { id: opts.wakeId, type: "time", value: opts.wakeValue },
  });
  wakeInput.value = opts.wakeValue;
  const sleepInput = el("input", {
    className: "time-input",
    attrs: { id: opts.sleepId, type: "time", value: opts.sleepValue },
  });
  sleepInput.value = opts.sleepValue;

  const notifyDraft = (): void => {
    opts.onDraftChange?.(wakeInput.value, sleepInput.value);
  };
  const commit = (): void => {
    notifyDraft();
    const w = parseTimeInput(wakeInput.value);
    const s = parseTimeInput(sleepInput.value);
    if (w !== null && s !== null && w !== s) {
      opts.onCommit(w, s);
    }
  };
  wakeInput.addEventListener("input", notifyDraft);
  sleepInput.addEventListener("input", notifyDraft);
  wakeInput.addEventListener("change", commit);
  sleepInput.addEventListener("change", commit);

  const expand = el("div", { className: "row-expand" }, [
    el("div", { className: "row-expand__item" }, [
      el("label", { className: "row-expand__label", text: opts.wakeLabel, attrs: { for: opts.wakeId } }),
      wakeInput,
    ]),
    el("div", { className: "row-expand__item" }, [
      el("label", { className: "row-expand__label", text: opts.sleepLabel, attrs: { for: opts.sleepId } }),
      sleepInput,
    ]),
  ]);
  return [toggleRow, expand];
}

export interface DeductionRowsOptions {
  toggleKey: string;
  rowLabel: string;
  valueText: string;
  inputId: string;
  draft: DeductionDraft;
  ariaLabel: string;
  maxMl: number;
  open: boolean;
  onToggle: () => void;
  presets?: {
    ariaLabel: string;
    selected: string | null;
    items: SegmentedItem<string>[];
    onSelect: (value: string) => void;
  };
  onInput?: (raw: string) => void;
  onValidChange: (ml: number) => void;
  onInvalidChange: (reason: "unset" | "empty" | "invalid") => void;
}

export function createDeductionRows(opts: DeductionRowsOptions): HTMLElement[] {
  const toggleRow = createActionRow({
    label: opts.rowLabel,
    value: opts.valueText,
    focusKey: opts.toggleKey,
    expanded: opts.open,
    onClick: opts.onToggle,
  });
  if (!opts.open) return [toggleRow];

  const maxMl = Math.max(0, opts.maxMl);
  const { field } = createUnitField({
    id: opts.inputId,
    value: readDeductionText(opts.draft),
    unit: "ml",
    ariaLabel: opts.ariaLabel,
    min: "0",
    max: String(maxMl),
    onInput: (raw) => {
      opts.draft.raw = raw;
      opts.onInput?.(raw);
    },
    onChange: (raw) => {
      opts.draft.raw = raw;
      const parsed = parseDeduction(opts.draft, maxMl);
      if (parsed.ok) opts.onValidChange(parsed.value);
      else opts.onInvalidChange(parsed.reason);
    },
  });

  const expand = el("div", { className: "row-expand" });
  if (opts.presets) {
    append(expand, createSegmented({ ...opts.presets, focusKey: opts.inputId }));
  }
  append(expand, field);
  return [toggleRow, expand];
}
