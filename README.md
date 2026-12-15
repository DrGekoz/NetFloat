<div align="center">

# NETFLOAT

### See your network breathe — without giving up screen space.

A Windows desktop widget that draws your download and upload traffic as a live braille
waveform. It rests as a small always-on-top pill, expands into a card when your pointer
touches it, and puts CPU, RAM, disk and GPU beside the network numbers.

**1 pill · 1 hover card · 21 themes · mirrored braille waveform · ports and processes on demand**

<a href="https://github.com/DrGekoz/NetFloat/releases/latest"><img src="https://img.shields.io/github/v/release/DrGekoz/NetFloat?style=for-the-badge&color=3fb9a1" alt="Release"></a>
<a href="https://github.com/DrGekoz/NetFloat/blob/main/LICENSE"><img src="https://img.shields.io/github/license/DrGekoz/NetFloat?style=for-the-badge&color=22c55e" alt="License"></a>
<img src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078D6?style=for-the-badge&logo=windows&logoColor=white" alt="Platform">
<img src="https://img.shields.io/badge/Rust-1.77%2B-000000?style=for-the-badge&logo=rust&logoColor=white" alt="Rust">
<img src="https://img.shields.io/badge/Tauri-2-24C8D8?style=for-the-badge&logo=tauri&logoColor=white" alt="Tauri">
<a href="https://github.com/DrGekoz/NetFloat/releases"><img src="https://img.shields.io/github/downloads/DrGekoz/NetFloat/total?style=for-the-badge&color=8b5cf6" alt="Downloads"></a>

[Install](#install) · [Features](#features) · [Themes](#themes) · [Build from source](#build-from-source) · [Credits](#credits)

</div>

---

<p align="center">
  <img src="assets/card.png" alt="NetFloat expanded card showing the mirrored braille waveform" width="760">
</p>

> **Build status — v0.1.0.** Working now: the always-on-top pill, live download/upload
> rates from OS counters, hover expansion into the card, the mirrored braille waveform,
> today's transferred totals that survive a restart, the CPU / RAM / disk / GPU meter
> row, a latency reading against 1.1.1.1:443 with a good / slow / timeout dot, the 22
> built-in palettes plus custom TOML themes with a live-previewing picker, a settings panel
> that writes straight to the config file in %APPDATA%, a frosted backdrop captured and
> blurred in Rust, a tray icon with a menu, a rebindable global hotkey (Ctrl+Alt+F), drag
> to move with the position remembered, and a native right-click menu. Everything else described below is the design
> being built, tracked in the
> repo's own ticket board. Nothing in this README is claimed as shipped until it is.

### Why the frost is captured, not borrowed

Windows 11 22H2 removed the blur-behind accent, and on this build both acrylic and the
DWM system backdrop paint an opaque tint instead of blurring what is behind — measured,
not assumed: the same band of the widget read identical pixels over a white text window
and over a dark desktop. So the widget captures the desktop around itself, blurs that
capture, and puts the glass wash over it. The trade is honest: it is a snapshot
refreshed a few times a second, not a live composition.

## Why it exists

Every network monitor answers *how much traffic*. Few answer *what shape it is*: a flat
line, a sawtooth of repeated bursts, a spike that lands every sixty seconds. You can see
those at a glance, and a glance is what tells you something is wrong before a call does.

[flow](https://github.com/programmersd21/flow) proved the idea as a terminal UI: a mirrored
braille waveform, download above the axis, upload below it. NetFloat takes that idea out of
the terminal and puts it on the desktop as a widget you leave running, adds the rest of the
machine beside it, and stays out of the way when something fullscreen takes over.

## What it does

| | |
| --- | --- |
| **The pill** | 208×36, always on top, dragging by the body, download and upload in tabular monospace |
| **The card** | expands on hover, shrinks on leave, or pins open on a left click |
| **The waveform** | mirrored braille dot grid, download above the axis, upload below, five-stop gradient per theme |
| **The numbers** | current rate, session peak, today's totals that survive a restart and roll over at midnight |
| **The machine** | CPU, RAM, disk read/write throughput and GPU utilisation under the waveform |
| **Latency** | a probe against one configurable host, with a good / slow / timeout dot |
| **Ports** | open TCP and UDP endpoints with state, process and PID, filterable by typing |
| **Processes** | per-process connection counts, complete when elevated, honest when not |
| **Discipline** | hides itself while a fullscreen game or video owns its monitor, returns on its own |

Nothing leaves the machine. No account, no daemon, no service, no telemetry. The only
traffic NetFloat generates is the latency probe, and that can be switched off.

## Features

- **Braille, not a blob.** The waveform is drawn dot by dot on a canvas, so the crest stays
  crisp and the gradient stays exact on every machine regardless of fonts.
- **Terminal soul, desktop body.** Monospace numbers, hairline borders, a palette borrowed
  from terminal themes rather than a generic dashboard gradient.
- **Costs nothing to leave on.** One sampling thread at one hertz; the UI interpolates to
  60fps so the graph is smooth without the sampler being busy.
- **Honest about permissions.** Ports and process names need Windows permissions an
  ordinary app does not have. NetFloat shows what it can, says what it cannot, and offers an
  Elevate action instead of quietly showing you half the answer.
- **Yours to theme.** 21 built-in palettes plus custom TOML files dropped into the themes
  folder.

## Install

Download the installer from the [latest release](https://github.com/DrGekoz/NetFloat/releases/latest):

| File | What it does |
| --- | --- |
| `NetFloat_*_x64-setup.exe` | per-user installer, optional start-on-login, clean uninstall |
| `NetFloat_*_x64_en-US.msi` | MSI for managed machines |
| `NetFloat_*_x64-portable.zip` | no install; keeps its config beside the executable |

Windows 10 or 11, x64. WebView2 is present on Windows 11 and installed by the installer on
Windows 10 if it is missing.

## Themes

`atelier` is the default. The picker also carries `linear`, `nord`, `dracula`, `gruvbox`,
`forest`, `monochrome`, `catppuccin`, `tokyo-night`, `rose-pine`, `kanagawa`, `ansi`,
`one-dark`, `everforest`, `solarized`, `monokai`, `ayu`, `github` and `flexoki`.

Custom palettes are TOML files in `%APPDATA%\NetFloat\themes\`:

```toml
name = "midnight"

text_dim   = "#3f4a63"
text_muted = "#7c88a8"
text_base  = "#c8d0e4"

down = ["#1e3a8a", "#1d4ed8", "#2b6fd6", "#4aa8f0", "#7fd4ff"]
up   = ["#7c2d12", "#b45309", "#d6892b", "#f0b45a", "#ffd98a"]
```

Gradient stops run axis first, crest last.

## Build from source

Requires Rust 1.77 or newer, Node 20 or newer, and the MSVC build tools with a Windows SDK.

```shell
git clone https://github.com/DrGekoz/NetFloat.git
cd NetFloat
npm install
npm run tauri dev      # run the widget
npm run tauri build    # installers in src-tauri/target/release/bundle
```

The front end also runs in a plain browser, which is how the screenshots in this README are
taken:

```shell
npm run dev            # http://localhost:1420, synthetic data, ?state=card for the card
```

Checks:

```shell
cd src-tauri && cargo test    # formatting, network filtering, sampler behaviour
npm run build                 # typecheck and bundle the front end
```

## Documentation

- [Architecture](docs/architecture.md) — the sampler seam, module boundaries, why the window resizes
- [Project dictionary](CONTEXT.md) — what each word in this project means

## Credits

NetFloat is an independent reimplementation inspired by [flow](https://github.com/programmersd21/flow)
by programmersd21 (MIT). No code was copied; the braille waveform idea, the mirrored
layout, the palette set and the "see your network breathe" spirit are theirs and worth
crediting. NetFloat exists because that idea deserved to live on the desktop.

## License

MIT. See [LICENSE](LICENSE).
