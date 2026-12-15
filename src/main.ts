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

type Surface = "rest" | "card" | "picker" | "settings";

interface PaletteDto {
  name: string;
  description: string;
  group: string;
  dim: string;
  muted: string;
  text: string;
  border: string;
  accent: string;
  good: string;
  warn: string;
  bad: string;
  down: string[];
  up: string[];
  background: string;
  custom: boolean;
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
const wantsSettings = params.get("state") === "settings";
const wantsCard =
  params.get("state") === "card" || params.get("state") === "picker" || wantsSettings;
const wantsPicker = params.get("state") === "picker";

const app = document.getElementById("app")!;
const canvas = document.getElementById("wave") as HTMLCanvasElement;
const wave = new BrailleWave(canvas);

let invoke: ((cmd: string, args?: Record<string, unknown>) => Promise<unknown>) | null = null;

let snapshot: Snapshot | null = null;
let lastSampleAt = performance.now();
let cadenceMs = 1000;
let surface: Surface = "rest";
let pinned = false;
let collapseTimer: number | null = null;
let palettes: PaletteDto[] = [];
let activePalette: PaletteDto | null = null;

/* ---------------- surface + palette ---------------- */

function setSurface(next: Surface) {
  if (next === surface) return;
  surface = next;
  app.dataset.state = next;
  if (invoke) {
    void invoke("set_surface", { surface: next });
    // The window moves and resizes; recapture once it has settled.
    window.setTimeout(() => void refreshFrost(), 220);
    window.setTimeout(() => void reportLayout(), 260);
  }
  // Resizing the window changes the canvas box; re-measure on the next frame.
  requestAnimationFrame(() => wave.resize());
}

let debugLayout = false;

/** One line of CSS rects to stderr, for harness runs only. */
async function reportLayout() {
  if (!invoke || !debugLayout) return;
  const describe = (selector: string) => {
    const node = document.querySelector(selector);
    if (!node) return `${selector}=missing`;
    const box = node.getBoundingClientRect();
    return `${selector}=${Math.round(box.x)},${Math.round(box.y)} ${Math.round(box.width)}x${Math.round(box.height)}`;
  };
  const report = [
    describe("#pill"),
    describe("#card"),
    describe(".meta"),
    describe("#latency"),
    describe("#theme-chip"),
    describe("#gear"),
    describe("#hotkey-input"),
    describe("#hotkey-status"),
    `dpr=${window.devicePixelRatio}`,
    `viewport=${window.innerWidth}x${window.innerHeight}`,
    `state=${app.dataset.state}`,
  ].join(" | ");
  try {
    await invoke("debug_note", { text: report });
  } catch {
    // Diagnostics must never break the widget.
  }
}

/** Capture the desktop around the widget, already blurred by Rust, and use it as
 * the glass backdrop. Windows' own blur is dead on this build, so this is the
 * real thing rather than a flat panel. */
async function refreshFrost() {
  if (!invoke) return;
  try {
    const url = (await invoke("frost_backdrop")) as string | null;
    if (typeof url === "string" && url.startsWith("data:image/png")) {
      document.documentElement.style.setProperty("--frost", `url("${url}")`);
    } else {
      // DWM is drawing the backdrop (or the effect is off): no capture layer.
      document.documentElement.style.removeProperty("--frost");
    }
  } catch (error) {
    console.error("netfloat: could not capture the backdrop", error);
  }
}

function expand() {
  if (collapseTimer !== null) {
    clearTimeout(collapseTimer);
    collapseTimer = null;
  }
  if (surface === "rest") setSurface("card");
}

function collapseSoon() {
  if (pinned || surface !== "card" || dragging) return;
  if (collapseTimer !== null) clearTimeout(collapseTimer);
  collapseTimer = window.setTimeout(() => {
    collapseTimer = null;
    if (!pinned && surface === "card") setSurface("rest");
  }, 400);
}

app.addEventListener("pointerenter", () => {
  // Mid-drag the window slides under the pointer again; growing the card there
  // would resize and jump the window while it is being moved.
  if (dragging) return;
  expand();
});
app.addEventListener("pointerleave", () => {
  // A drag moves the window out from under the pointer; that is not leaving.
  if (dragging) return;
  collapseSoon();
});

/** One place for pin/unpin, so the click, Escape and the menu agree. */
function togglePin() {
  pinned = !pinned;
  if (pinned) {
    expand();
  } else if (surface !== "rest") {
    setSurface("rest");
  }
}

app.addEventListener("click", (event) => {
  const target = event.target as HTMLElement | null;
  // The picker and the theme chip manage their own clicks; a click inside them
  // must not also toggle the pin underneath.
  if (target && target.closest("#picker, #settings, .theme-chip, .gear")) return;
  // A drag ends with a click event on some platforms; that is not a pin request.
  if (dragging) return;
  togglePin();
  if (pinned) expand();
  else if (surface !== "rest") setSurface("rest");
});

window.addEventListener("keydown", (event) => {
  if (event.key !== "Escape") return;
  if (surface === "picker") {
    closePicker();
    return;
  }
  if (surface === "settings") {
    closeSettings();
    return;
  }
  if (pinned) {
    pinned = false;
    setSurface("rest");
  }
});

/* ---------------- drag, right-click, per-monitor DPR ---------------- */

// A press that moves is a drag; a press that stays still is a click (which pins).
// Threshold of 4px keeps a shaky click from turning into a drag.
let pressing = false;
let dragging = false;
let pressX = 0;
let pressY = 0;

app.addEventListener("pointerdown", (event) => {
  if (event.button !== 0) return;
  const target = event.target as HTMLElement | null;
  if (target && target.closest("button, input, a, #picker, #settings")) return;
  pressing = true;
  dragging = false;
  pressX = event.screenX;
  pressY = event.screenY;
});

app.addEventListener("pointermove", (event) => {
  if (!pressing || dragging) return;
  if (Math.abs(event.screenX - pressX) + Math.abs(event.screenY - pressY) > 4) {
    dragging = true;
    pressing = false;
    if (invoke) void invoke("begin_drag");
    watchDragEnd();
  }
});

window.addEventListener("pointerup", () => {
  pressing = false;
  // Let the click that follows this pointerup see the flag, then clear it.
  window.setTimeout(() => {
    dragging = false;
  }, 0);
});

/** A started drag belongs to the OS, and the page stops getting pointer events.
 * Poll the button until it is released, then hand the widget back to hover. */
function watchDragEnd() {
  const call = invoke;
  if (!call) return;
  const timer = window.setInterval(async () => {
    let down = false;
    try {
      down = (await call("left_button_down")) as boolean;
    } catch {
      down = false;
    }
    if (!down) {
      window.clearInterval(timer);
      dragging = false;
      // If the pointer came to rest over the widget, the hover state reopens it.
      if (app.matches(":hover")) expand();
    }
  }, 200);
}

app.addEventListener("contextmenu", (event) => {
  event.preventDefault();
  if (invoke) void invoke("context_menu", { pinned });
});

// Moving between displays changes the ratio the layout is drawn at; tell Rust so
// the surface is re-sized for the new monitor.
let lastScale = window.devicePixelRatio;
window.setInterval(() => {
  if (window.devicePixelRatio === lastScale) return;
  lastScale = window.devicePixelRatio;
  const call = invoke;
  if (!call) return;
  void call("set_ui_scale", { scale: lastScale }).then(() => call("set_surface", { surface }));
}, 1000);

/* ---------------- palettes ---------------- */

/** Browser-only palettes so the surface can be staged without the Rust core. */
const DEMO_PALETTES: PaletteDto[] = [
  {
    name: "atelier",
    description: "sea-glass sage download, vivid cyan upload",
    group: "Flow",
    dim: "#a5bbb7",
    muted: "#d0e0dc",
    text: "#e5f0ed",
    border: "#405a56",
    accent: "#a6d189",
    good: "#6fdc9a",
    warn: "#e8c46a",
    bad: "#e5735f",
    down: ["#4fa991", "#69c49b", "#91d588", "#c0e795", "#f0f7b0"],
    up: ["#489fc0", "#5ebfd1", "#7fd8d8", "#a8ebe0", "#e0fcef"],
    background: "rgba(14, 19, 22, 0.58)",
    custom: false,
  },
  {
    name: "dracula",
    description: "gothic lavender and vibrant green",
    group: "Cool",
    dim: "#8be9fd",
    muted: "#bd93f9",
    text: "#f8f8f2",
    border: "#44475a",
    accent: "#ff79c6",
    good: "#6fdc9a",
    warn: "#e8c46a",
    bad: "#e5735f",
    down: ["#7c68c8", "#987fe2", "#bd93f9", "#d6acff", "#f0daff"],
    up: ["#32a868", "#45c67a", "#50fa7b", "#8afba8", "#c9fdd7"],
    background: "rgba(14, 16, 22, 0.58)",
    custom: false,
  },
  {
    name: "nord",
    description: "polar frost blues and quiet contrast",
    group: "Cool",
    dim: "#9fb3cc",
    muted: "#c6d3e2",
    text: "#e5e9f0",
    border: "#3b4252",
    accent: "#88c0d0",
    good: "#6fdc9a",
    warn: "#e8c46a",
    bad: "#e5735f",
    down: ["#5e81ac", "#6f9bc2", "#81a1c1", "#88c0d0", "#c5e4ed"],
    up: ["#4c8c8a", "#66a8a5", "#8fbcbb", "#a3be8c", "#d4e6c8"],
    background: "rgba(13, 16, 21, 0.58)",
    custom: false,
  },
  {
    name: "gruvbox",
    description: "warm moss green and muted aqua",
    group: "Earth",
    dim: "#b5a28c",
    muted: "#d4c5a8",
    text: "#ebdbb2",
    border: "#3c3836",
    accent: "#fe8019",
    good: "#6fdc9a",
    warn: "#e8c46a",
    bad: "#e5735f",
    down: ["#689d6a", "#82b164", "#98bb5a", "#b8bb26", "#e2e08c"],
    up: ["#458588", "#64a398", "#83a598", "#a8c5b8", "#d5e6dc"],
    background: "rgba(13, 15, 18, 0.58)",
    custom: false,
  },
];

function rgba(hex: string, alpha: number) {
  const value = hex.replace("#", "");
  const r = parseInt(value.slice(0, 2), 16);
  const g = parseInt(value.slice(2, 4), 16);
  const b = parseInt(value.slice(4, 6), 16);
  return `rgba(${r}, ${g}, ${b}, ${alpha})`;
}

/** Replace the alpha of an rgba() colour, so one setting controls glass opacity
 * for every theme without any palette having to know about it. */
function withAlpha(colour: string, alpha: number) {
  const match = /rgba?\(([^)]+)\)/.exec(colour);
  const clamped = Math.max(0.05, Math.min(1, alpha));
  if (!match) return colour;
  const parts = match[1].split(",").map((value) => Number.parseFloat(value.trim()));
  if (parts.length < 3) return colour;
  return `rgba(${Math.round(parts[0])}, ${Math.round(parts[1])}, ${Math.round(parts[2])}, ${clamped.toFixed(3)})`;
}

/** Push a palette into the CSS custom properties every surface reads. */
function applyPalette(palette: PaletteDto) {
  const root = document.documentElement.style;
  // Opacity is independent of the theme: the palette supplies the colour, the
  // setting supplies the alpha.
  const wash = withAlpha(palette.background, config?.opacity ?? 0.58);
  root.setProperty("--bg", wash);
  root.setProperty("--bg-hover", wash);
  root.setProperty("--text", palette.text);
  root.setProperty("--muted", palette.muted);
  root.setProperty("--dim", palette.dim);
  root.setProperty("--accent", palette.accent);
  root.setProperty("--border", rgba(palette.border, 0.38));
  root.setProperty("--border-strong", rgba(palette.border, 0.62));
  palette.down.forEach((colour, index) => root.setProperty(`--down-${index}`, colour));
  palette.up.forEach((colour, index) => root.setProperty(`--up-${index}`, colour));

  wave.setPalette({ down: palette.down, up: palette.up, axis: rgba(palette.dim, 0.55) });

  const chip = document.getElementById("theme-chip");
  if (chip) chip.textContent = palette.name;
  document.body.dataset.theme = palette.name;
}

function markActiveTheme(name: string) {
  for (const button of document.querySelectorAll<HTMLElement>(".swatch")) {
    button.classList.toggle("active", button.dataset.name === name);
  }
}

function buildPicker() {
  const grid = document.getElementById("picker-grid");
  if (!grid) return;
  grid.replaceChildren();

  for (const palette of palettes) {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "swatch";
    button.dataset.name = palette.name;
    button.title = palette.description || palette.name;

    const name = document.createElement("span");
    name.className = "swatch-name";
    name.textContent = palette.name;

    const bar = document.createElement("span");
    bar.className = "swatch-bar";
    bar.style.background = `linear-gradient(90deg, ${palette.down.join(", ")})`;

    button.append(name, bar);
    button.addEventListener("pointerenter", () => applyPalette(palette));
    button.addEventListener("focus", () => applyPalette(palette));
    button.addEventListener("click", (event) => {
      event.stopPropagation();
      void commitTheme(palette.name);
    });
    grid.append(button);
  }

  // Leaving the list without choosing puts the saved palette back.
  grid.addEventListener("pointerleave", () => {
    if (activePalette) applyPalette(activePalette);
  });
  markActiveTheme(activePalette?.name ?? "");
}

async function commitTheme(name: string) {
  if (invoke) {
    try {
      activePalette = (await invoke("set_theme", { name })) as PaletteDto;
    } catch (error) {
      console.error("netfloat: theme switch failed", error);
      return;
    }
  } else {
    const found = palettes.find((palette) => palette.name === name);
    if (found) activePalette = found;
  }
  if (!activePalette) return;
  applyPalette(activePalette);
  markActiveTheme(activePalette.name);
}

function openPicker() {
  pinned = true;
  buildPicker();
  setSurface("picker");
}

function closePicker() {
  pinned = false;
  if (activePalette) applyPalette(activePalette);
  setSurface("card");
}

document.getElementById("gear")?.addEventListener("click", (event) => {
  event.stopPropagation();
  if (surface === "settings") closeSettings();
  else openSettings();
});

document.getElementById("theme-chip")?.addEventListener("click", (event) => {
  event.stopPropagation();
  if (surface === "picker") closePicker();
  else openPicker();
});

/* ---------------- settings ---------------- */

interface ConfigView {
  theme: string;
  units: string;
  cadence_ms: number;
  opacity: number;
  monitor: number;
  latency_host: string;
  latency_port: number;
  latency_enabled: boolean;
  autostart: boolean;
  reduced_motion: boolean;
  hotkey: string;
  show_pcm: boolean;
}

let config: ConfigView | null = null;
let monitorCount = 1;

function settingRow(label: string, controls: HTMLElement[]): HTMLElement {
  const row = document.createElement("div");
  row.className = "setting";
  const name = document.createElement("span");
  name.className = "setting-label";
  name.textContent = label;
  const holder = document.createElement("div");
  holder.className = "setting-controls";
  holder.append(...controls);
  row.append(name, holder);
  return row;
}

function choice(text: string, active: boolean, onPick: () => void): HTMLButtonElement {
  const button = document.createElement("button");
  button.type = "button";
  button.className = "choice";
  button.textContent = text;
  button.setAttribute("aria-pressed", active ? "true" : "false");
  button.addEventListener("click", (event) => {
    event.stopPropagation();
    onPick();
  });
  return button;
}

/** Merge a patch, let Rust clamp it, and take the result as the truth. */
async function patch(patchBody: Partial<ConfigView>) {
  if (!invoke) {
    if (config) config = { ...config, ...patchBody };
    renderSettings();
    return;
  }
  try {
    config = (await invoke("config_set", { patch: patchBody })) as ConfigView;
    applyConfig();
    renderSettings();
  } catch (error) {
    console.error("netfloat: settings change failed", error);
  }
}

function applyConfig() {
  if (!config) return;
  document.body.classList.toggle("reduced-motion", config.reduced_motion);
  // Opacity is independent of the theme: the theme supplies the colour, this
  // scales its alpha, so every palette gets the same transparency control.
  if (activePalette) applyPalette(activePalette);
}

function renderSettings() {
  const rows = document.getElementById("settings-rows");
  if (!rows || !config) return;
  rows.replaceChildren();

  rows.append(
    settingRow("theme", [
      choice(config.theme, true, () => {
        openPicker();
      }),
    ]),
  );

  rows.append(
    settingRow("units", [
      choice("bytes", config.units === "bytes", () => void patch({ units: "bytes" })),
      choice("bits", config.units === "bits", () => void patch({ units: "bits" })),
    ]),
  );

  rows.append(
    settingRow("cadence", [
      choice("0.5s", config.cadence_ms === 500, () => void patch({ cadence_ms: 500 })),
      choice("1s", config.cadence_ms === 1000, () => void patch({ cadence_ms: 1000 })),
      choice("2s", config.cadence_ms === 2000, () => void patch({ cadence_ms: 2000 })),
    ]),
  );

  rows.append(
    settingRow("opacity", [
      choice("35%", config.opacity < 0.42, () => void patch({ opacity: 0.35 })),
      choice("45%", config.opacity >= 0.42 && config.opacity < 0.52, () => void patch({ opacity: 0.45 })),
      choice("58%", config.opacity >= 0.52 && config.opacity < 0.65, () => void patch({ opacity: 0.58 })),
      choice("75%", config.opacity >= 0.65, () => void patch({ opacity: 0.75 })),
    ]),
  );

  const latencyChoices = [
    choice(config.latency_enabled ? "on" : "off", config.latency_enabled, () =>
      void patch({ latency_enabled: !config?.latency_enabled }),
    ),
  ];
  for (const host of ["1.1.1.1", "8.8.8.8", "9.9.9.9"]) {
    latencyChoices.push(
      choice(host, config.latency_host === host, () => void patch({ latency_host: host })),
    );
  }
  rows.append(settingRow("latency", latencyChoices));

  const monitorChoices: HTMLButtonElement[] = [];
  for (let index = 0; index < Math.max(1, monitorCount) && index < 4; index += 1) {
    monitorChoices.push(
      choice(
        index === 0 ? "main" : `${index + 1}`,
        config.monitor === index,
        () => void patch({ monitor: index }),
      ),
    );
  }
  rows.append(settingRow("monitor", monitorChoices));

  rows.append(
    settingRow("motion", [
      choice("full", !config.reduced_motion, () => void patch({ reduced_motion: false })),
      choice("reduced", config.reduced_motion, () => void patch({ reduced_motion: true })),
    ]),
  );

  rows.append(
    settingRow("autostart", [
      choice(config.autostart ? "on" : "off", true, () =>
        void patch({ autostart: !config?.autostart }),
      ),
    ]),
  );

  const hotkeyHolder = document.createElement("div");
  hotkeyHolder.className = "hotkey-holder";
  hotkeyHolder.append(hotkeyControl());
  const hotkeyStatus = document.createElement("span");
  hotkeyStatus.className = "hotkey-status";
  hotkeyStatus.id = "hotkey-status";
  hotkeyStatus.textContent = "";
  hotkeyHolder.append(hotkeyStatus);
  rows.append(settingRow("hotkey", [hotkeyHolder]));
  void refreshHotkeyStatus();

  const path = document.getElementById("settings-path");
  if (path) path.textContent = "%APPDATA%\\NetFloat\\config.toml";
}

/** The hotkey row: click it, press the combination, Enter saves it. */
function hotkeyControl(): HTMLElement {
  const input = document.createElement("input");
  input.className = "hotkey-input";
  input.id = "hotkey-input";
  input.value = config?.hotkey ?? "";
  input.spellcheck = false;
  input.title = "Click, press the combination, Enter to save";

  input.addEventListener("keydown", (event) => {
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Enter") {
      void patch({ hotkey: input.value });
      input.blur();
      return;
    }
    if (event.key === "Escape") {
      input.value = config?.hotkey ?? "";
      input.blur();
      return;
    }
    if (["Control", "Alt", "Shift", "Meta"].includes(event.key)) return;
    const parts: string[] = [];
    if (event.ctrlKey) parts.push("Ctrl");
    if (event.altKey) parts.push("Alt");
    if (event.shiftKey) parts.push("Shift");
    if (event.metaKey) parts.push("Super");
    const key = event.key.length === 1 ? event.key.toUpperCase() : event.key;
    parts.push(key);
    input.value = parts.join("+");
  });

  return input;
}

/** Say out loud whether the shortcut actually registered. */
async function refreshHotkeyStatus() {
  const target = document.getElementById("hotkey-status");
  if (!target) return;
  if (!invoke) {
    target.textContent = "preview mode";
    return;
  }
  try {
    target.textContent = (await invoke("hotkey_status")) as string;
  } catch (error) {
    target.textContent = "unknown";
  }
}

function openSettings() {
  pinned = true;
  if (!config) {
    void loadConfig();
  } else {
    renderSettings();
  }
  setSurface("settings");
}

function closeSettings() {
  pinned = false;
  setSurface("card");
}

async function loadConfig() {
  if (!invoke) {
    config = DEMO_CONFIG;
  } else {
    try {
      const [loaded, count] = await Promise.all([
        invoke("config_get") as Promise<ConfigView>,
        invoke("monitor_count") as Promise<number>,
      ]);
      config = loaded;
      monitorCount = typeof count === "number" ? count : 1;
    } catch (error) {
      console.error("netfloat: could not read the settings", error);
      return;
    }
  }
  applyConfig();
  renderSettings();
}

const DEMO_CONFIG: ConfigView = {
  theme: "atelier",
  units: "bytes",
  cadence_ms: 1000,
  opacity: 0.58,
  monitor: 0,
  latency_host: "1.1.1.1",
  latency_port: 443,
  latency_enabled: true,
  autostart: false,
  reduced_motion: false,
  hotkey: "Ctrl+Alt+N",
  show_pcm: true,
};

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
    const [list, current] = await Promise.all([
      call("themes_list") as Promise<PaletteDto[]>,
      call("active_theme") as Promise<PaletteDto>,
    ]);
    palettes = list;
    activePalette = current;
    applyPalette(activePalette);

    await subscribe("netfloat://open-settings", () => {
      openSettings();
    });
    await subscribe("netfloat://open-picker", () => {
      openPicker();
    });
    await subscribe("netfloat://toggle-pin", () => {
      togglePin();
    });
    await subscribe("netfloat://config", (event) => {
      const incoming = event.payload as ConfigView | null;
      if (incoming && typeof incoming === "object") {
        config = incoming;
        applyConfig();
        renderSettings();
      }
    });

    // Tell Rust the ratio the layout actually uses, then re-apply the current
    // surface so the window matches its CSS size.
    try {
      await call("set_ui_scale", { scale: window.devicePixelRatio });
      await call("set_surface", { surface });
      // Re-applied after the resize, which anchors the bottom-right corner and
      // would otherwise shift the restored position by the size difference.
      await call("apply_saved_position");
    } catch (error) {
      console.error("netfloat: could not report the pixel ratio", error);
    }

    await loadConfig();
    await refreshFrost();

    try {
      debugLayout = (await call("debug_layout_enabled")) === true;
      if (debugLayout) {
        const describe = (selector: string) => {
          const node = document.querySelector(selector);
          if (!node) return `${selector}=missing`;
          const box = node.getBoundingClientRect();
          return `${selector}=${Math.round(box.x)},${Math.round(box.y)} ${Math.round(box.width)}x${Math.round(box.height)}`;
        };
        const report = [
          describe("#card"),
          describe(".meta"),
          describe("#latency"),
          describe("#theme-chip"),
          describe("#gear"),
    describe("#hotkey-input"),
    describe("#hotkey-status"),
          `dpr=${window.devicePixelRatio}`,
          `viewport=${window.innerWidth}x${window.innerHeight}`,
        ].join(" | ");
        await call("debug_note", { text: report });
      }
    } catch (error) {
      console.error("netfloat: layout report failed", error);
    }
    // The desktop behind can change at any time; refresh while we are visible.
    window.setInterval(() => {
      if (document.visibilityState === "visible") void refreshFrost();
    }, 2500);

    const initial = (await call("current_snapshot")) as Snapshot | null;
    if (initial) applySnapshot(initial);

    await subscribe<Snapshot>("netfloat://sample", (received) => applySnapshot(received.payload));
    await subscribe<PaletteDto>("netfloat://theme", (received) => {
      activePalette = received.payload;
      applyPalette(activePalette);
      markActiveTheme(activePalette.name);
    });
  } else {
    palettes = DEMO_PALETTES;
    activePalette = DEMO_PALETTES[0];
    config = DEMO_CONFIG;
    applyPalette(activePalette);
    applySnapshot(buildDemoSnapshot());
  }

  if (wantsCard) {
    pinned = true;
    surface = wantsSettings ? "settings" : wantsPicker ? "picker" : "card";
    app.dataset.state = surface;
    if (wantsPicker) buildPicker();
    if (wantsSettings) {
      if (!config) config = DEMO_CONFIG;
      renderSettings();
    }
    requestAnimationFrame(() => wave.resize());
  }

  if (params.get("stage") === "1") {
    document.body.classList.add("staged");
    const stage = document.getElementById("stage")!;
    stage.style.width = wantsCard ? "380px" : "208px";
    stage.style.height = wantsSettings
      ? "300px"
      : wantsPicker
        ? "296px"
        : wantsCard
          ? "184px"
          : "36px";
  }

  if (params.get("debug") === "1") {
    const rel = (selector: string, base: string) => {
      const node = document.querySelector(selector);
      const anchor = document.querySelector(base);
      if (!node || !anchor) return "missing";
      const box = node.getBoundingClientRect();
      const origin = anchor.getBoundingClientRect();
      return `${Math.round(box.x - origin.x)},${Math.round(box.y - origin.y)} ${Math.round(box.width)}x${Math.round(box.height)}`;
    };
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
      `picker=${rect("#picker")}`,
      `gearRel=${rel("#gear", "#card")} chipRel=${rel("#theme-chip", "#card")} latencyRel=${rel("#latency", "#card")} metaRel=${rel(".meta", "#card")}`,
      `themeChip=${rect("#theme-chip")} text=${document.getElementById("theme-chip")?.textContent}`,
      `swatches=${document.querySelectorAll(".swatch").length}`,
      `swatchRel=${(() => { const buttons = document.querySelectorAll(".swatch"); const second = buttons[1]; const picker = document.getElementById("picker"); if (!second || !picker) return "missing"; const b = second.getBoundingClientRect(); const p = picker.getBoundingClientRect(); return `${Math.round(b.x - p.x)},${Math.round(b.y - p.y)} ${Math.round(b.width)}x${Math.round(b.height)}`; })()}`,
      `gridScroll=${document.getElementById("picker-grid")?.scrollHeight ?? 0}/${document.getElementById("picker-grid")?.clientHeight ?? 0}`,
      `latencyChip=${rect("#latency")} hidden=${document.getElementById("latency")?.hidden} text=${document.getElementById("latency-text")?.textContent}`,
      `rows=${getComputedStyle(document.getElementById("card")!).gridTemplateRows}`,
      `pillDisplay=${getComputedStyle(document.getElementById("pill")!).display}`,
    ].join(" | ");
  }

  window.addEventListener("resize", () => wave.resize());
  requestAnimationFrame(frame);
}

void boot();
