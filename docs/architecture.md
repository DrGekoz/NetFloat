# Architecture

One sampling thread, one transparent window, and a single seam between them.

```text
┌─────────────────────────┐        Snapshot        ┌──────────────────────┐
│  sampler thread (1 Hz)  │ ─────────────────────► │  webview (60 fps)    │
│  network · system · gpu │   netfloat://sample    │  pill · card · wave  │
└─────────────────────────┘                        └──────────────────────┘
            ▲                                                  │
            └──────────── config + commands (invoke) ──────────┘
```

## The seam

The only thing Rust sends the UI is a **snapshot**: current rates, session peaks,
today's totals and the recent waveform history, each rate already formatted into a
number and a unit. The UI never formats bytes, never reads a counter, and never
decides what "MB" means. It draws what it is given.

The only things the UI asks Rust for are commands: grow or shrink the widget, read
the last snapshot, open an overlay, change a setting. Everything else is event-driven.

Keeping the seam this narrow is what lets the front end run in a plain browser with
synthetic data, which is how the screenshots in the README are produced and how a
visual regression is caught without launching the desktop app.

## Modules

| Module | Owns | Does not |
| --- | --- | --- |
| `model` | `Snapshot`, `Rate`, `Size` — the value pushed to the UI | touch the OS |
| `units` | every byte-to-string decision, both unit modes | know about time |
| `sampler` | the cadence, the counters, peaks and today's totals | draw anything |
| `sampler::net` | which adapters count, reading their counters | decide units |
| `lib` | the window, its placement, the commands, the tray | sample |

Later tickets add `history` (persistence), `theme` (palettes), `net::ports`,
`net::processes`, `net::ping` and `probe::fullscreen` beside these, each with the
same shape: one job, tested through its output rather than its internals.

## Why the window resizes instead of the page

The widget is two sizes: a 208×36 pill and a 380×150 card. A transparent Tauri window
sized for the card would leave a large invisible rectangle swallowing clicks over
whatever window sits underneath, which is unacceptable for an always-on-top overlay
when clicks are meant to reach the app below the widget's visible pixels only.

So the window really does resize, and it resizes with its bottom-right corner pinned:

```text
   before                    after
   ┌────┐                ┌──────────┐
   │pill│      ───►      │   card   │
   └────┘                └──────────┘
     ▲                         ▲
     └──── same corner ────────┘
```

That keeps the card growing up and to the left from wherever the user parked the
pill, so it never walks off the edge of the screen or under the taskbar.

## Braille, drawn not typed

flow's waveform is braille because it lived in a terminal. On the desktop the honest
equivalent is a braille **dot grid**, not a braille font: a cell is two dots wide and
four tall, and compositing glyphs would hand the dot pitch to whatever font the
machine happens to have, which breaks the crest and the gradient on machines without
a braille-capable monospace.

`src/wave.ts` therefore owns the dot grid: columns at a fixed pitch, a scale that
follows the rolling peak with a floor so an idle link still shows movement, a
five-stop ramp per direction (axis dim, crest bright), and interpolation between the
one-second samples so the scroll is smooth at 60 fps without the sampler working
harder than once a second.

## Data on disk

| Path | Contents |
| --- | --- |
| `%APPDATA%\NetFloat\config.toml` | every setting, hand-editable |
| `%APPDATA%\NetFloat\stats.json` | today's totals and peaks, written atomically |
| `%APPDATA%\NetFloat\themes\*.toml` | custom palettes |

No database, no service, no daemon, no account. Killing the process loses nothing but
the last second of samples.
