// The braille dot renderer.
//
// The waveform is drawn as a dot grid, not as font glyphs: a braille cell is
// two dots wide and four tall, but compositing glyphs would hand control of the
// dot pitch to whatever font the machine happens to have. Drawing the dots
// ourselves keeps the crest crisp and the gradient exact everywhere.

export type Sample = [number, number];

const PITCH_X = 4; // px between dot columns
const PITCH_Y = 5; // px between dot rows
const DOT = 3; // px size of one dot

export interface Palette {
  down: string[];
  up: string[];
  axis: string;
}

export const DEFAULT_PALETTE: Palette = {
  down: ["#0b3b3a", "#1f7a6b", "#3fb9a1", "#6fe3c8", "#a8f0dd"],
  up: ["#06333f", "#0a6c86", "#12a9c9", "#38d3ec", "#8bf0ff"],
  axis: "#36465e",
};

/** How many dot columns and rows a given canvas size holds. */
export function gridFor(width: number, height: number) {
  const cols = Math.max(1, Math.floor(width / PITCH_X));
  const rawRows = Math.max(2, Math.floor(height / PITCH_Y));
  const rows = rawRows - (rawRows % 2); // even, so the axis sits on a clean row
  return { cols, rows };
}

/**
 * Which dot column maps to which fractional sample. Exposed for tests: the
 * mapping is the part that goes wrong silently.
 */
export function sampleIndexFor(
  column: number,
  cols: number,
  sampleCount: number,
  progress: number,
): number {
  if (sampleCount === 0) return 0;
  const position = sampleCount - cols + column - progress;
  return Math.min(sampleCount - 1, Math.max(0, position));
}

/** Interpolate between the two nearest samples. */
export function valueAtIndex(
  history: Sample[],
  index: number,
): Sample {
  if (history.length === 0) return [0, 0];
  const lo = Math.floor(index);
  const hi = Math.min(history.length - 1, lo + 1);
  const frac = index - lo;
  const a = history[Math.max(0, Math.min(history.length - 1, lo))];
  const b = history[hi];
  return [a[0] + (b[0] - a[0]) * frac, a[1] + (b[1] - a[1]) * frac];
}

/** Height in dots for a value against the current scale. */
export function dotsFor(value: number, scale: number, halfRows: number): number {
  if (!Number.isFinite(value) || value <= 0 || scale <= 0) return 0;
  const ratio = Math.min(1, value / scale);
  return Math.max(ratio > 0 ? 1 : 0, Math.round(ratio * halfRows));
}

/** Vertical scale for a history.
 *
 *  A pure maximum is wrong for real traffic: one spike flattens every other
 *  column into a single dot and the graph stops breathing for the rest of the
 *  window. A high percentile keeps ordinary traffic readable, lets a genuine
 *  spike run off the crest (clipping is honest, flat is not), and the floor
 *  keeps an idle link from rendering as a dead line. */
export function scaleFor(history: Sample[]): number {
  if (history.length === 0) return 1024;
  const values: number[] = [];
  let current = 0;
  for (let i = 0; i < history.length; i++) {
    const [down, up] = history[i];
    values.push(Math.max(down, up));
    if (i === history.length - 1) current = Math.max(down, up);
  }
  values.sort((a, b) => a - b);
  const percentile = values[Math.min(values.length - 1, Math.floor(values.length * 0.92))];
  return Math.max(percentile * 1.08, current * 1.02, 1024);
}

function mix(a: string, b: string, t: number): string {
  const pa = parseHex(a);
  const pb = parseHex(b);
  const r = Math.round(pa[0] + (pb[0] - pa[0]) * t);
  const g = Math.round(pa[1] + (pb[1] - pa[1]) * t);
  const bl = Math.round(pa[2] + (pb[2] - pa[2]) * t);
  return `rgb(${r},${g},${bl})`;
}

function parseHex(hex: string): [number, number, number] {
  const value = hex.replace("#", "");
  return [
    parseInt(value.slice(0, 2), 16),
    parseInt(value.slice(2, 4), 16),
    parseInt(value.slice(4, 6), 16),
  ];
}

/** Colour along a five-stop ramp: 0 = axis, 1 = crest. */
export function rampColor(stops: string[], t: number): string {
  const clamped = Math.min(1, Math.max(0, t));
  const scaled = clamped * (stops.length - 1);
  const index = Math.min(stops.length - 2, Math.floor(scaled));
  return mix(stops[index], stops[index + 1], scaled - index);
}

export class BrailleWave {
  private ctx: CanvasRenderingContext2D;
  private width = 0;
  private height = 0;
  private dpr = 1;

  constructor(
    private canvas: HTMLCanvasElement,
    private palette: Palette = DEFAULT_PALETTE,
  ) {
    const ctx = canvas.getContext("2d");
    if (!ctx) throw new Error("canvas 2d context unavailable");
    this.ctx = ctx;
    this.resize();
  }

  setPalette(palette: Palette) {
    this.palette = palette;
  }

  resize() {
    const rect = this.canvas.getBoundingClientRect();
    this.dpr = window.devicePixelRatio || 1;
    this.width = Math.max(1, Math.round(rect.width));
    this.height = Math.max(1, Math.round(rect.height));
    this.canvas.width = Math.round(this.width * this.dpr);
    this.canvas.height = Math.round(this.height * this.dpr);
    this.ctx.setTransform(this.dpr, 0, 0, this.dpr, 0, 0);
  }

  /** Draw the whole waveform. `progress` is 0..1 through the newest sample. */
  render(history: Sample[], progress: number) {
    const ctx = this.ctx;
    const { cols, rows } = gridFor(this.width, this.height);
    // The axis sits below the middle: download traffic is almost always the
    // larger of the two, so giving it more of the box uses the space instead of
    // leaving a dead band under a shallow upload trace.
    const halfDown = Math.max(2, Math.round(rows * 0.62));
    const halfUp = Math.max(1, rows - halfDown);
    const axisRow = halfDown;
    const scale = scaleFor(history);

    ctx.clearRect(0, 0, this.width, this.height);

    // Axis line, one hair above the dot grid.
    ctx.fillStyle = this.palette.axis;
    ctx.fillRect(0, axisRow * PITCH_Y - 1, this.width, 1);

    if (history.length === 0) return;

    const downStops = this.palette.down;
    const upStops = this.palette.up;
    const colourCache = new Map<string, string>();

    for (let column = 0; column < cols; column++) {
      const index = sampleIndexFor(column, cols, history.length, progress);
      const [down, up] = valueAtIndex(history, index);
      const x = column * PITCH_X;

      const downDots = dotsFor(down, scale, halfDown);
      for (let dot = 0; dot < downDots; dot++) {
        const row = axisRow - 1 - dot;
        if (row < 0) break;
        const t = downDots > 1 ? dot / (downDots - 1) : 1;
        const key = `d${Math.round(t * 24)}`;
        let colour = colourCache.get(key);
        if (!colour) {
          colour = rampColor(downStops, t);
          colourCache.set(key, colour);
        }
        ctx.fillStyle = colour;
        ctx.fillRect(x, row * PITCH_Y, DOT, DOT);
      }

      const upDots = dotsFor(up, scale, halfUp);
      for (let dot = 0; dot < upDots; dot++) {
        const row = axisRow + dot;
        if (row >= rows) break;
        const t = upDots > 1 ? dot / (upDots - 1) : 1;
        const key = `u${Math.round(t * 24)}`;
        let colour = colourCache.get(key);
        if (!colour) {
          colour = rampColor(upStops, t);
          colourCache.set(key, colour);
        }
        ctx.fillStyle = colour;
        ctx.fillRect(x, row * PITCH_Y, DOT, DOT);
      }
    }
  }
}
