# NetFloat — project dictionary

The vocabulary this project uses. Terms here mean exactly one thing everywhere: in the
spec, the docs, the code and the UI. Anything not listed is general programming language
and should not be given a project-specific meaning.

- **pill** — the resting state of the widget: a small always-on-top bar showing download
  and upload rate. Not a window, not a card.
- **card** — the expanded state of the widget, grown from the pill, holding the waveform,
  rates, latency and meter row.
- **pin** — the user's decision to keep the card open regardless of where the pointer is.
  A pinned card is still the card; pinning is a state of the widget, not a second window.
- **sample** — one read of the machine's counters at one moment. The sampler produces one
  per cadence tick.
- **snapshot** — the complete value pushed to the UI for one sample: rates, totals,
  metrics, latency, and the recent waveform history. The UI never sees anything smaller.
- **cadence** — how often a sample is taken. Default one second. Distinct from the UI's
  frame rate, which is how often a snapshot is *drawn*.
- **rate** — bytes (or bits) per second, current and smoothed. **peak** is the highest rate
  seen since launch.
- **totals** — bytes transferred today, persisted across restarts, reset at local midnight.
- **axis** — the horizontal centre line of the waveform. Download is drawn above it,
  upload below it.
- **crest** — the point of a waveform column furthest from the axis. The crest takes the
  brightest gradient stop.
- **meter row** — the four compact bars for CPU, RAM, disk throughput and GPU that sit
  under the waveform. Never called "stats", "gauges" or "widgets".
- **overlay** — a secondary surface opened from the widget (ports, processes, theme
  picker, settings). Overlays are separate windows; they are not part of the card.
- **probe** — the periodic latency measurement against one configured host. Off is a valid
  state.
- **palette** — the colours and gradients of one theme. A **theme** is a named palette plus
  its display name.
- **hide-on-fullscreen** — the rule that the widget conceals itself while a fullscreen app
  owns the widget's own monitor. Not "auto-hide", which is ambiguous with tray hiding.
- **elevate** — relaunching the app with administrator rights so ports and process data
  become complete. Declining leaves the app running in its degraded state.
