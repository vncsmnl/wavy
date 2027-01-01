import type { Day } from "./contract";
import { parseTimeInput } from "./i18n";

type AttrValue = string | number | boolean | null | undefined;
export type Child = Node | string | null | undefined | false;

export interface ElOptions {
  className?: string;
  text?: string;
  attrs?: Record<string, AttrValue>;
  on?: Partial<{ [K in keyof HTMLElementEventMap]: (ev: HTMLElementEventMap[K]) => void }>;
}

export function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  opts: ElOptions = {},
  children: Child[] = [],
): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  if (opts.className) node.className = opts.className;
  if (opts.text !== undefined) node.textContent = opts.text;
  if (opts.attrs) {
    for (const [k, v] of Object.entries(opts.attrs)) {
      if (v === undefined || v === null || v === false) continue;
      node.setAttribute(k, v === true ? "" : String(v));
    }
  }
  if (opts.on) {
    for (const [type, handler] of Object.entries(opts.on)) {
      if (handler) node.addEventListener(type, handler as EventListener);
    }
  }
  for (const child of children) {
    if (!child) continue;
    node.appendChild(typeof child === "string" ? document.createTextNode(child) : child);
  }
  return node;
}

export function clear(node: Element): void {
  while (node.firstChild) node.removeChild(node.firstChild);
}

export function append(parent: Element, ...children: Child[]): void {
  for (const child of children) {
    if (!child) continue;
    parent.appendChild(typeof child === "string" ? document.createTextNode(child) : child);
  }
}

/** Updates the single polite live region, clearing first so repeated messages still announce. */
export function announce(text: string): void {
  const live = document.getElementById("live");
  if (!live || !text) return;
  live.textContent = "";
  requestAnimationFrame(() => {
    live.textContent = text;
  });
}

export interface SegmentedItem<T extends string> {
  value: T;
  label: string;
}

export interface SegmentedOptions<T extends string> {
  items: SegmentedItem<T>[];
  selected: T | null;
  ariaLabel: string;
  focusKey: string;
  role?: "radiogroup" | "tablist";
  compact?: boolean;
  onSelect: (value: T) => void;
}

export function createSegmented<T extends string>(opts: SegmentedOptions<T>): HTMLDivElement {
  const isTabs = opts.role === "tablist";
  const group = el("div", {
    className: opts.compact ? "segmented segmented--compact" : "segmented",
    attrs: {
      role: isTabs ? "tablist" : "radiogroup",
      "aria-label": opts.ariaLabel,
    },
  });

  const buttons: HTMLButtonElement[] = [];
  const selectedIndex = opts.items.findIndex((it) => it.value === opts.selected);
  const focusableIndex = selectedIndex >= 0 ? selectedIndex : 0;

  opts.items.forEach((item, index) => {
    const isSelected = item.value === opts.selected;
    const btn = el("button", {
      className: isSelected ? "segmented__btn is-active" : "segmented__btn",
      text: item.label,
      attrs: {
        type: "button",
        role: isTabs ? "tab" : "radio",
        "data-focus-key": `${opts.focusKey}-${item.value}`,
        "aria-selected": isTabs ? String(isSelected) : undefined,
        "aria-checked": isTabs ? undefined : String(isSelected),
        tabindex: index === focusableIndex ? 0 : -1,
      },
      on: {
        click: () => opts.onSelect(item.value),
        keydown: (ev) => {
          if (btn.getAttribute("aria-disabled") === "true") return;
          let next = index;
          if (ev.key === "ArrowRight" || ev.key === "ArrowDown") {
            next = (index + 1) % opts.items.length;
          } else if (ev.key === "ArrowLeft" || ev.key === "ArrowUp") {
            next = (index - 1 + opts.items.length) % opts.items.length;
          } else if (ev.key === "Home") {
            next = 0;
          } else if (ev.key === "End") {
            next = opts.items.length - 1;
          } else {
            return;
          }
          ev.preventDefault();
          const targetItem = opts.items[next];
          const targetBtn = buttons[next];
          if (!targetItem || !targetBtn) return;
          buttons.forEach((b, bi) => {
            b.tabIndex = bi === next ? 0 : -1;
          });
          targetBtn.focus();
          opts.onSelect(targetItem.value);
        },
      },
    });
    buttons.push(btn);
    group.appendChild(btn);
  });

  return group;
}

export function createSwitch(
  checked: boolean,
  ariaLabel: string,
  onToggle: (next: boolean) => void,
  focusKey: string,
  disabled = false,
): HTMLButtonElement {
  return el(
    "button",
    {
      className: checked ? "switch is-on" : "switch",
      attrs: {
        type: "button",
        role: "switch",
        "aria-checked": String(checked),
        "aria-label": ariaLabel,
        "data-focus-key": focusKey,
        "aria-disabled": disabled ? "true" : undefined,
      },
      on: {
        click: () => {
          if (!disabled) onToggle(!checked);
        },
      },
    },
    [el("span", { className: "switch__knob", attrs: { "aria-hidden": "true" } })],
  );
}

// Local calendar-day helpers (never use UTC Date.parse on YYYY-MM-DD).

export interface DayParts {
  year: number;
  month: number; // 1..12
  day: number; // 1..31
}

export function parseDay(day: Day): DayParts {
  const parts = day.split("-");
  return {
    year: Number(parts[0] ?? 2026),
    month: Number(parts[1] ?? 1),
    day: Number(parts[2] ?? 1),
  };
}

export function formatDay(year: number, month: number, day: number): Day {
  return `${String(year).padStart(4, "0")}-${String(month).padStart(2, "0")}-${String(day).padStart(2, "0")}`;
}

export function addDays(day: Day, delta: number): Day {
  const { year, month, day: d } = parseDay(day);
  const date = new Date(year, month - 1, d + delta, 12, 0, 0, 0);
  return formatDay(date.getFullYear(), date.getMonth() + 1, date.getDate());
}

export function daysInMonth(year: number, month1to12: number): number {
  return new Date(year, month1to12, 0, 12, 0, 0, 0).getDate();
}

export function monthRange(year: number, month1to12: number): { from: Day; to: Day } {
  const last = daysInMonth(year, month1to12);
  return {
    from: formatDay(year, month1to12, 1),
    to: formatDay(year, month1to12, last),
  };
}

export function shiftMonth(
  year: number,
  month1to12: number,
  delta: number,
): { year: number; month: number } {
  const date = new Date(year, month1to12 - 1 + delta, 15, 12, 0, 0, 0);
  return { year: date.getFullYear(), month: date.getMonth() + 1 };
}

/** Returns rows of 7 items (Day or null padding) starting on Sunday. */
export function buildMonthGrid(year: number, month1to12: number): (Day | null)[][] {
  const firstDow = new Date(year, month1to12 - 1, 1, 12, 0, 0, 0).getDay();
  const total = daysInMonth(year, month1to12);
  const cells: (Day | null)[] = [];
  for (let i = 0; i < firstDow; i += 1) cells.push(null);
  for (let d = 1; d <= total; d += 1) cells.push(formatDay(year, month1to12, d));
  while (cells.length % 7 !== 0) cells.push(null);

  const rows: (Day | null)[][] = [];
  for (let i = 0; i < cells.length; i += 7) {
    rows.push(cells.slice(i, i + 7));
  }
  return rows;
}

export function localDayOf(ms: number): Day {
  const date = new Date(ms);
  return formatDay(date.getFullYear(), date.getMonth() + 1, date.getDate());
}

export function extractLocalTimeInput(ms: number): string {
  const date = new Date(ms);
  const h = String(date.getHours()).padStart(2, "0");
  const m = String(date.getMinutes()).padStart(2, "0");
  return `${h}:${m}`;
}

export function combineDayAndTime(day: Day, timeStr: string): number | null {
  const minutes = parseTimeInput(timeStr);
  if (minutes === null) return null;
  const { year, month, day: d } = parseDay(day);
  return new Date(year, month - 1, d, 0, minutes, 0, 0).getTime();
}

export function newEntryId(): string {
  return typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
    ? crypto.randomUUID()
    : `e-${Date.now()}-${Math.random().toString(16).slice(2, 10)}`;
}

export interface SavedFocus {
  id: string | null;
  focusKey: string | null;
  timeDraft?: string;
  selStart: number | null;
  selEnd: number | null;
}

export function captureFocus(root: HTMLElement): SavedFocus | null {
  const active = document.activeElement;
  if (!(active instanceof HTMLElement) || !root.contains(active)) return null;
  const id = active.id || null;
  const focusKey = active.getAttribute("data-focus-key");
  if (!id && !focusKey) return null;
  const isInput = active instanceof HTMLInputElement;
  let selStart: number | null = null;
  let selEnd: number | null = null;
  if (isInput) {
    try {
      selStart = active.selectionStart;
      selEnd = active.selectionEnd;
    } catch {
      selStart = null;
      selEnd = null;
    }
  }
  // Keep unfinished typing separate from the valid time used on blur.
  const timeDraft = isInput && active.matches(".row-expand .time-input") && parseTimeInput(active.value) === null
    ? active.value : undefined;
  return { id, focusKey, selStart, selEnd, timeDraft };
}

export function restoreFocus(root: HTMLElement, saved: SavedFocus | null): void {
  if (!saved) return;
  let target: HTMLElement | null = null;
  if (saved.id) {
    target = root.querySelector(`[id="${saved.id}"]`);
  }
  if (!target && saved.focusKey) {
    target = root.querySelector(`[data-focus-key="${saved.focusKey}"]`);
  }
  if (!target || (target as HTMLButtonElement).disabled) return;
  target.focus();
  if (target instanceof HTMLInputElement && saved.selStart !== null && saved.selEnd !== null) {
    try {
      if (saved.timeDraft !== undefined) target.value = saved.timeDraft;
      target.setSelectionRange(saved.selStart, saved.selEnd);
    } catch {
      // number/time inputs do not support setSelectionRange.
    }
  }
}
