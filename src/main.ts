import { BrailleWave, type Sample } from "./wave";

interface Rate {
  bps: number;
  number: string;
  unit: string;
}

interface Size {
  bytes: number;
  number: string;
  unit: string;
}

interface Metrics {
  cpuPct: number;
  ramPct: number;
  ramUsed: Size;
  diskRead: Rate;
  diskWrite: Rate;
  gpuPct: number;
  gpuAvailable: boolean;
}

interface Latency {
  target: string;
  ms: number | null;
  health: "good" | "slow" | "bad" | "timeout";
}

interface Snapshot {
  seq: number;
  down: Rate;
  up: Rate;
  peakDown: Rate;
  peakUp: Rate;
  todayDown: Size;
  todayUp: Size;
  metrics: Metrics;
  latency: Latency | null;
  history: Sample[];
}

const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
const params = new URLSearchParams(window.location.search);
const wantsCard = params.get("state") === "card";

const app = document.getElementById("app")!;
const canvas = document.getElementById("wave") as HTMLCanvasElement;
const wave = new BrailleWave(canvas);

let invoke: ((cmd: string, args?: Record<string, unknown>) => Promise<unknown>) | null = null;

let snapshot: Snapshot | null = null;
let lastSampleAt = performance.now();
let cadenceMs = 1000;
let expanded = false;
let pinned = false;
let collapseTimer: number | null = null;

/* ---------------- expansion ---------------- */

function setExpanded(next: boolean) {
  if (next === expanded) return;
  expanded = next;
  app.dataset.state = next ? "card" : "rest";
  if (invoke) void invoke("set_expanded", { expanded: next });
  // Resizing the window changes the canvas box; re-measure on the next frame.
  requestAnimationFrame(() => wave.resize());
}

function expand() {
  if (collapseTimer !== null) {
    clearTimeout(collapseTimer);
    collapseTimer = null;
  }
  setExpanded(true);
}

function collapseSoon() {
  if (pinned) return;
  if (collapseTimer !== null) clearTimeout(collapseTimer);
  collapseTimer = window.setTimeout(() => {
    collapseTimer = null;
    if (!pinned) setExpanded(false);
  }, 400);
}

app.addEventListener("pointerenter", expand);
app.addEventListener("pointerleave", collapseSoon);

app.addEventListener("click", () => {
  pinned = !pinned;
  if (pinned) expand();
});

window.addEventListener("keydown", (event) => {
  if (event.key === "Escape" && pinned) {
    pinned = false;
    setExpanded(false);
  }
});

/* ---------------- rendering ---------------- */

function text(id: string, value: string) {
  const node = document.getElementById(id);
  if (node) node.textContent = value;
}

/** Eight cells, filled to the nearest eighth: a terminal-style bar. */
function renderBar(id: string, pct: number) {
  const el = document.getElementById(id);
  if (!el) return;
  const cells = 8;
  const clamped = Number.isFinite(pct) ? Math.min(100, Math.max(0, pct)) : 0;
  const filled = Math.round((clamped / 100) * cells);
  el.innerHTML =
    (filled > 0 ? `<i>${"█".repeat(filled)}</i>` : "") + "░".repeat(cells - filled);
}

function applyMetrics(metrics: Metrics) {
  renderBar("bar-cpu", metrics.cpuPct);
  renderBar("bar-ram", metrics.ramPct);
  renderBar("bar-gpu", metrics.gpuAvailable ? metrics.gpuPct : 0);

  text("val-cpu", `${Math.round(metrics.cpuPct)}%`);
  text("val-ram", `${Math.round(metrics.ramPct)}%`);
  text("val-gpu", metrics.gpuAvailable ? `${Math.round(metrics.gpuPct)}%` : "--");

  const short = (rate: Rate) => `${rate.number}${rate.unit.replace("/s", "")}`;
  text("val-disk", `${short(metrics.diskRead)} · ${short(metrics.diskWrite)}`);
}

function applyLatency(latency: Latency | null) {
  const chip = document.getElementById("latency");
  if (!chip) return;
  if (!latency) {
    chip.hidden = true;
    return;
  }
  chip.hidden = false;
  chip.className = `latency ${latency.health}`;
  chip.title = `probe: ${latency.target}`;
  text("latency-text", latency.ms === null ? "timeout" : `${latency.ms} ms`);
}

function applySnapshot(next: Snapshot) {
  snapshot = next;
  lastSampleAt = performance.now();

  text("pill-down", next.down.number);
  text("pill-down-unit", next.down.unit);
  text("pill-up", next.up.number);
  text("pill-up-unit", next.up.unit);

  text("card-down", next.down.number);
  text("card-down-unit", next.down.unit);
  text("card-up", next.up.number);
  text("card-up-unit", next.up.unit);

  text("peak-down", `${next.peakDown.number} ${next.peakDown.unit}`);
  text("peak-up", `${next.peakUp.number} ${next.peakUp.unit}`);

  text("today-down", `${next.todayDown.number} ${next.todayDown.unit}`);
  text("today-up", `${next.todayUp.number} ${next.todayUp.unit}`);

  applyMetrics(next.metrics);
  applyLatency(next.latency ?? null);
}

function frame() {
  const progress = Math.min(1, (performance.now() - lastSampleAt) / cadenceMs);
  wave.render(snapshot ? snapshot.history : [], progress);
  requestAnimationFrame(frame);
}

/* ---------------- demo data (browser only) ----------------
   The widget is Rust-first; this exists so the UI can be opened and
   screenshotted in a plain browser without the Tauri shell. */

function demoRate(bps: number): Rate {
  const units = ["B", "KB", "MB", "GB"];
  let value = bps;
  let index = 0;
  while (value >= 1024 && index < units.length - 1) {
    value /= 1024;
    index += 1;
  }
  const number = (value < 10 ? value.toFixed(2) : value < 100 ? value.toFixed(1) : value.toFixed(0))
    .replace(/\.0+$/, "")
    .replace(/(\.\d*?)0+$/, "$1");
  return { bps, number, unit: `${units[index]}/s` };
}

function demoHistory(count = 600): Sample[] {
  // A repeated burst pattern with drift and noise: this is the shape flow's own
  // README points at, and it exercises the renderer's scale far better than
  // uniform noise does.
  const out: Sample[] = [];
  let envelope = 1;
  for (let i = 0; i < count; i++) {
    if (i % 26 === 0) envelope = 0.35 + Math.random() * 0.65;
    envelope *= 0.9;
    const drift = 0.8 + 0.2 * Math.sin(i / 58) + 0.1 * Math.sin(i / 11);
    const down = (820_000 * drift + 5_400_000 * envelope) * (0.86 + Math.random() * 0.28);
    const up = down * (0.2 + 0.05 * Math.sin(i / 9) + Math.random() * 0.07);
    out.push([Math.max(0, down), Math.max(0, up)]);
  }
  return out;
}

function buildDemoSnapshot(): Snapshot {
  const history = demoHistory();
  const last = history[history.length - 1];
  let peakDown = 0;
  let peakUp = 0;
  for (const [down, up] of history) {
    peakDown = Math.max(peakDown, down);
    peakUp = Math.max(peakUp, up);
  }
  return {
    seq: history.length,
    down: demoRate(last[0]),
    up: demoRate(last[1]),
    peakDown: demoRate(peakDown),
    peakUp: demoRate(peakUp),
    todayDown: { bytes: 12_900_000_000, number: "12.0", unit: "GB" },
    todayUp: { bytes: 1_240_000_000, number: "1.15", unit: "GB" },
    metrics: {
      cpuPct: 34,
      ramPct: 61,
      ramUsed: { bytes: 12_600_000_000, number: "11.7", unit: "GB" },
      diskRead: demoRate(12_400_000),
      diskWrite: demoRate(3_100_000),
      gpuPct: 8,
      gpuAvailable: true,
    },
    latency: { target: "1.1.1.1", ms: 24, health: "good" },
    history,
  };
}

/* ---------------- boot ---------------- */

async function boot() {
  if (isTauri) {
    const core = await import("@tauri-apps/api/core");
    const call = core.invoke as (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
    invoke = call;

    const event = await import("@tauri-apps/api/event");
    const subscribe = event.listen as unknown as <T>(
      name: string,
      handler: (payload: { payload: T }) => void,
    ) => Promise<() => void>;
    const initial = (await call("current_snapshot")) as Snapshot | null;
    if (initial) applySnapshot(initial);

    await subscribe<Snapshot>("netfloat://sample", (received) => applySnapshot(received.payload));
  } else {
    applySnapshot(buildDemoSnapshot());
  }

  if (wantsCard) {
    pinned = true;
    expanded = true;
    app.dataset.state = "card";
    requestAnimationFrame(() => wave.resize());
  }

  if (params.get("stage") === "1") {
    document.body.classList.add("staged");
    const stage = document.getElementById("stage")!;
    stage.style.width = wantsCard ? "380px" : "208px";
    stage.style.height = wantsCard ? "156px" : "36px";
  }

  if (params.get("debug") === "1") {
    const rect = (selector: string) => {
      const node = document.querySelector(selector);
      if (!node) return "missing";
      const box = node.getBoundingClientRect();
      return `${Math.round(box.x)},${Math.round(box.y)} ${Math.round(box.width)}x${Math.round(box.height)}`;
    };
    document.title = [
      `viewport=${window.innerWidth}x${window.innerHeight}`,
      `state=${app.dataset.state}`,
      `pill=${rect("#pill")}`,
      `card=${rect("#card")}`,
      `wave=${rect("#wave")}`,
      `rates=${rect(".rates")}`,
      `downCol=${rect(".col.down")}`,
      `upCol=${rect(".col.up")}`,
      `upText=${document.getElementById("card-up")?.textContent}`,
      `meters=${rect(".meters")}`,
      `meta=${rect(".meta")}`,
      `latencyChip=${rect("#latency")} hidden=${document.getElementById("latency")?.hidden} text=${document.getElementById("latency-text")?.textContent}`,
      `rows=${getComputedStyle(document.getElementById("card")!).gridTemplateRows}`,
      `pillDisplay=${getComputedStyle(document.getElementById("pill")!).display}`,
    ].join(" | ");
  }

  window.addEventListener("resize", () => wave.resize());
  requestAnimationFrame(frame);
}

void boot();
