//! The sampling thread: owns the cadence and every OS counter read.

mod net;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter};

use crate::model::{Rate, Size, Snapshot};
use crate::units::UnitMode;

pub use net::NetSampler;

/// Samples kept for the waveform, oldest first.
pub const HISTORY_CAPACITY: usize = 600;

/// State shared with the command handlers.
#[derive(Default)]
pub struct Shared {
    pub last: Mutex<Option<Snapshot>>,
    pub mode: Mutex<Option<UnitMode>>,
}

impl Shared {
    pub fn unit_mode(&self) -> UnitMode {
        self.mode.lock().unwrap().unwrap_or(UnitMode::Bytes)
    }
}

/// Start the sampling thread. It never exits; the process ending is how it stops.
pub fn spawn(app: AppHandle, shared: Arc<Shared>, cadence: Duration) {
    std::thread::Builder::new()
        .name("netfloat-sampler".into())
        .spawn(move || run(app, shared, cadence))
        .expect("failed to spawn the sampler thread");
}

fn run(app: AppHandle, shared: Arc<Shared>, cadence: Duration) {
    let mut net = NetSampler::new();
    let mut history: Vec<[f64; 2]> = Vec::with_capacity(HISTORY_CAPACITY);
    let mut peak_down = 0.0_f64;
    let mut peak_up = 0.0_f64;
    let mut today_down = 0_u64;
    let mut today_up = 0_u64;
    let mut seq = 0_u64;
    let mut previous = Instant::now();

    loop {
        std::thread::sleep(cadence);

        let now = Instant::now();
        let elapsed = now.duration_since(previous).as_secs_f64().max(0.001);
        previous = now;

        let (down, up) = net.poll(elapsed);

        peak_down = peak_down.max(down);
        peak_up = peak_up.max(up);
        today_down = today_down.saturating_add((down * elapsed).round() as u64);
        today_up = today_up.saturating_add((up * elapsed).round() as u64);

        history.push([down, up]);
        if history.len() > HISTORY_CAPACITY {
            history.remove(0);
        }

        let mode = shared.unit_mode();
        seq += 1;
        let snapshot = Snapshot {
            seq,
            down: Rate::new(down, mode),
            up: Rate::new(up, mode),
            peak_down: Rate::new(peak_down, mode),
            peak_up: Rate::new(peak_up, mode),
            today_down: Size::new(today_down, mode),
            today_up: Size::new(today_up, mode),
            history: history.clone(),
        };

        *shared.last.lock().unwrap() = Some(snapshot.clone());
        let _ = app.emit("netfloat://sample", &snapshot);
    }
}
