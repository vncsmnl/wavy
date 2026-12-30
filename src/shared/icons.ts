export type IconName =
  | "plus"
  | "check"
  | "play"
  | "chev"
  | "chevLeft"
  | "dots"
  | "clock"
  | "pause"
  | "up"
  | "snooze"
  | "bars"
  | "gear"
  | "warn";

const SVG_NS = "http://www.w3.org/2000/svg";

// Exact paths from docs/design/build_nivel.py (24x24 viewBox).
const ICON_PATHS: Record<IconName, string> = {
  plus: "M12 5V19M5 12H19",
  check: "M5 12.5L9.5 17L19 7.5",
  play: "M8 5.5V18.5L18 12Z",
  chev: "M9.5 6L15.5 12L9.5 18",
  chevLeft: "M14.5 6L8.5 12L14.5 18",
  dots: "M5.5 12H6.5M11.5 12H12.5M17.5 12H18.5",
  clock:
    "M12 7.5V12L15 14M12 3.5C7.3 3.5 3.5 7.3 3.5 12C3.5 16.7 7.3 20.5 12 20.5C16.7 20.5 20.5 16.7 20.5 12C20.5 7.3 16.7 3.5 12 3.5Z",
  pause: "M9 6V18M15 6V18",
  up: "M6 14.5L12 8.5L18 14.5",
  snooze:
    "M12 8V12.5L15 14M5 5L3 7M19 5L21 7M12 5C8.1 5 5 8.1 5 12.5C5 16.9 8.1 20 12 20C15.9 20 19 16.9 19 12.5C19 8.1 15.9 5 12 5Z",
  bars: "M6 19V11M12 19V5M18 19V14",
  gear: "M4 7H14M18 7H20M16 5V9M4 17H6M10 17H20M8 15V19",
  warn: "M12 8V13M12 16.5V16.6M12 3.5L21.5 20H2.5Z",
};

export function createIcon(name: IconName, size = 16, strokeWidth = 2): SVGSVGElement {
  const svg = document.createElementNS(SVG_NS, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("width", String(size));
  svg.setAttribute("height", String(size));
  svg.setAttribute("fill", "none");
  svg.setAttribute("aria-hidden", "true");
  svg.setAttribute("focusable", "false");
  svg.classList.add("icon");

  const path = document.createElementNS(SVG_NS, "path");
  path.setAttribute("d", ICON_PATHS[name]);
  path.setAttribute("stroke", "currentColor");
  path.setAttribute("stroke-width", String(strokeWidth));
  path.setAttribute("stroke-linecap", "round");
  path.setAttribute("stroke-linejoin", "round");
  if (name === "play") {
    path.setAttribute("fill", "currentColor");
  }

  svg.appendChild(path);
  return svg;
}
