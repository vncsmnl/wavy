/** Raises the water as a wave that spreads from where the drop lands. */

const WIDTH = 330;
const STEP = 5;
const COLUMNS = WIDTH / STEP + 1;
const POINTS = 2 * WIDTH / STEP + 1;
/** The wave starts when the drop touches the water. */
const DELAY = 230;
const DURATION = 1700;
const ORIGIN = WIDTH * 0.53;
const REACH = 100;

/** Surface height at a column and moment. The back wave runs `lag` pixels behind. */
type Shape = (x: number, t: number, lag: number) => number;

interface Layer {
  path: SVGPathElement;
  svg: SVGSVGElement;
  rest: string;
  lag: number;
  /** Height of the drifting wave at rest, matching its path. */
  base: (x: number) => number;
}

/** The paths at rest are chains of cubic arcs with evenly spaced handles, so each is a parabola. */
const arcs = (middle: number, length: number, first: 1 | -1) => (x: number): number => {
  const part = x / length;
  const t = part % 1;
  return middle + first * (Math.floor(part) % 2 ? -1 : 1) * 24 * t * (1 - t);
};

const smooth = (t: number): number => {
  const c = Math.min(1, Math.max(0, t));
  return c * c * (3 - 2 * c);
};

const columnOf = (heights: number[], x: number): number => {
  const column = Math.min(heights.length - 1, Math.max(0, x / STEP));
  const left = Math.floor(column);
  return heights[left]! + ((heights[left + 1] ?? heights[left]!) - heights[left]!) * (column - left);
};

export class Swell {
  private readonly layers: Layer[];
  private readonly level: HTMLElement;
  private frame = 0;
  /** Current height of the surface, in screen columns. Null while the water rests. */
  private heights: number[] | null = null;

  constructor(level: HTMLElement) {
    this.level = level;
    const layer = (name: string, lag: number, base: Layer["base"]): Layer => {
      const svg = level.querySelector<SVGSVGElement>(`.water__wave--${name}`)!;
      const path = svg.querySelector("path")!;
      return { svg, path, rest: path.getAttribute("d")!, lag, base };
    };
    this.layers = [
      layer("back", 26, arcs(10, WIDTH / 4, -1)),
      layer("front", 0, arcs(12, WIDTH / 2, 1)),
    ];
  }

  /** Heights are distances from the top of the tile. A `pause` holds the water in view before it fills up. */
  rise(from: number | number[], to: number, pause: number | null): void {
    this.move(from, to, DELAY, DURATION, this.wave(from, to, pause));
  }

  /** Takes a moving surface back down, without a wave. */
  fall(from: number[], to: number): void {
    this.move(from, to, 0, 520, (x, t) => {
      const old = columnOf(from, x);
      return old + (to - old) * (1 - (1 - t) ** 3);
    });
  }

  private wave(from: number | number[], to: number, pause: number | null): Shape {
    const start = typeof from === "number" ? Array.from({ length: COLUMNS }, () => from) : from;
    const stop = pause === null ? to : Math.max(to, Math.min(pause, ...start));
    // A small glass still makes a wave, and a full bottle does not make a storm.
    const crest = Math.min(15, 9 + Math.max(0, start[0]! - stop) * 0.12);
    return (x, t, lag) => {
      const old = columnOf(start, x);
      // Rounded near the middle, so the first crest is a dome and not a peak.
      const distance = Math.hypot(x - ORIGIN, 24) - 24;
      const front = -70 + (WIDTH * 0.53 + 2 * REACH + 70) * (1 - (1 - t) ** 1.3) - lag;
      const behind = front - distance;
      const hump = Math.exp(-((behind / 44) ** 2)) + 0.3 * Math.exp(-(((behind - 105) / 46) ** 2));
      const filled = smooth(behind / REACH + 0.35);
      const top = smooth((t - 0.62) / 0.38);
      return old + (stop - old) * filled + (to - stop) * top - crest * hump * smooth((1 - t) * 4);
    };
  }

  private move(from: number | number[], to: number, delay: number, duration: number, height: Shape): void {
    cancelAnimationFrame(this.frame);
    const low = Math.max(to, ...(typeof from === "number" ? [from] : from));
    this.level.style.transform = `translateY(${low}px)`;
    let began: number | undefined;
    const draw = (now: number): void => {
      began ??= now;
      const t = Math.min(1, Math.max(0, (now - began - delay) / duration));
      if (t === 1) {
        this.cancel();
        return;
      }
      for (const { path, svg, lag, base } of this.layers) {
        const drift = new DOMMatrix(getComputedStyle(svg).transform).m41;
        let d = "";
        for (let i = 0; i < POINTS; i++) {
          const x = i * STEP;
          d += `${i ? "L" : "M"}${x} ${(base(x) + height(x + drift, t, lag) - low).toFixed(2)}`;
        }
        path.setAttribute("d", `${d}V24H0Z`);
      }
      this.heights = Array.from({ length: COLUMNS }, (_, i) => height(i * STEP, t, 0));
      this.frame = requestAnimationFrame(draw);
    };
    draw(performance.now());
    began = undefined;
  }

  /** Puts the water at rest. Returns the shape it had, so another rise can go on from there. */
  cancel(): number[] | null {
    cancelAnimationFrame(this.frame);
    const heights = this.heights;
    if (!heights) return null;
    this.heights = null;
    this.level.style.transform = "";
    for (const { path, rest } of this.layers) path.setAttribute("d", rest);
    return heights;
  }

  /** Height under the drop while the water moves. */
  get surface(): number | null {
    return this.heights?.[Math.round(ORIGIN / STEP)] ?? null;
  }
}
