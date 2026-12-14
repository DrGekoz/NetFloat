//! Latency to one configurable host, measured on its own thread.
//!
//! Measured as a TCP handshake round trip, not an ICMP echo. ICMP is the
//! traditional ping, but it is also the thing corporate networks and some ISP
//! CPEs quietly filter, and an ICMP probe then reports "unreachable" while the
//! internet is perfectly fine. A connect to an open port measures the same single
//! round trip, needs no elevation, and fails only when the path or the host is
//! genuinely not answering.
//!
//! Runs off the sampling thread: a probe that hangs for its full timeout must
//! never delay the network counters.

use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Default probe target: Cloudflare's resolver, whose 443 is always listening.
pub const DEFAULT_TARGET: &str = "1.1.1.1";
pub const DEFAULT_PORT: u16 = 443;
pub const DEFAULT_INTERVAL: Duration = Duration::from_secs(3);
pub const DEFAULT_TIMEOUT: Duration = Duration::from_millis(1200);
/// How many recent readings feed the displayed average.
const WINDOW: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    Good,
    Slow,
    Bad,
    Timeout,
}

impl Health {
    pub fn as_str(self) -> &'static str {
        match self {
            Health::Good => "good",
            Health::Slow => "slow",
            Health::Bad => "bad",
            Health::Timeout => "timeout",
        }
    }
}

/// Thresholds in milliseconds. A game feels bad past ~80 ms and awful past 200.
pub fn health(ms: u32) -> Health {
    if ms <= 80 {
        Health::Good
    } else if ms <= 200 {
        Health::Slow
    } else {
        Health::Bad
    }
}

/// One measured round trip, or `None` when the host did not answer in time.
pub fn measure(host: &str, port: u16, timeout: Duration) -> Option<u32> {
    let started = Instant::now();
    let addrs = (host, port).to_socket_addrs().ok()?;
    for addr in addrs {
        if TcpStream::connect_timeout(&addr, timeout).is_ok() {
            return Some(started.elapsed().as_millis().min(u32::MAX as u128) as u32);
        }
    }
    None
}

/// What the UI is told about the probe.
#[derive(Clone, Debug)]
pub struct Reading {
    pub target: String,
    pub ms: Option<u32>,
    pub health: Health,
    /// Recent readings, oldest first, for the average.
    recent: Vec<u32>,
}

impl Reading {
    fn new(target: &str) -> Self {
        Self {
            target: target.to_string(),
            ms: None,
            health: Health::Timeout,
            recent: Vec::with_capacity(WINDOW),
        }
    }

    fn record(&mut self, sample: Option<u32>) {
        match sample {
            Some(ms) => {
                self.recent.push(ms);
                if self.recent.len() > WINDOW {
                    self.recent.remove(0);
                }
                let sum: u32 = self.recent.iter().sum();
                let average = (sum as f64 / self.recent.len() as f64).round() as u32;
                self.ms = Some(average);
                self.health = health(average);
            }
            None => {
                // A single timeout clears the average: a stale "24 ms" sitting
                // beside a dead link is worse than no number at all.
                self.recent.clear();
                self.ms = None;
                self.health = Health::Timeout;
            }
        }
    }
}

/// Shared between the probe thread and the sampler.
pub struct State {
    pub reading: Mutex<Reading>,
    pub enabled: AtomicBool,
    pub target: Mutex<(String, u16)>,
}

impl State {
    pub fn new(target: (String, u16)) -> Arc<Self> {
        Arc::new(Self {
            reading: Mutex::new(Reading::new(&target.0)),
            enabled: AtomicBool::new(true),
            target: Mutex::new((target.0, target.1)),
        })
    }

    pub fn snapshot(&self) -> Option<(String, Option<u32>, Health)> {
        if !self.enabled.load(Ordering::Relaxed) {
            return None;
        }
        let reading = self.reading.lock().unwrap();
        Some((reading.target.clone(), reading.ms, reading.health))
    }
}

/// Start the probe thread. It stops when the process does.
pub fn spawn(state: Arc<State>) {
    std::thread::Builder::new()
        .name("netfloat-latency".into())
        .spawn(move || loop {
            if !state.enabled.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(500));
                continue;
            }

            let (host, port) = {
                let target = state.target.lock().unwrap();
                (target.0.clone(), target.1)
            };

            let sample = measure(&host, port, DEFAULT_TIMEOUT);
            {
                let mut reading = state.reading.lock().unwrap();
                reading.target = host;
                reading.record(sample);
            }

            std::thread::sleep(DEFAULT_INTERVAL);
        })
        .expect("failed to spawn the latency thread");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thresholds_read_the_way_players_expect() {
        assert_eq!(health(1), Health::Good);
        assert_eq!(health(80), Health::Good);
        assert_eq!(health(81), Health::Slow);
        assert_eq!(health(200), Health::Slow);
        assert_eq!(health(201), Health::Bad);
    }

    #[test]
    fn average_is_taken_over_recent_samples() {
        let mut reading = Reading::new("1.1.1.1");
        reading.record(Some(10));
        reading.record(Some(30));
        assert_eq!(reading.ms, Some(20));
        assert_eq!(reading.health, Health::Good);
    }

    #[test]
    fn a_timeout_clears_the_number_instead_of_leaving_it_stale() {
        let mut reading = Reading::new("1.1.1.1");
        reading.record(Some(12));
        assert_eq!(reading.ms, Some(12));
        reading.record(None);
        assert_eq!(reading.ms, None);
        assert_eq!(reading.health, Health::Timeout);
        // and the next success starts a fresh window
        reading.record(Some(60));
        assert_eq!(reading.ms, Some(60));
    }

    #[test]
    fn window_keeps_only_the_latest_samples() {
        let mut reading = Reading::new("1.1.1.1");
        for ms in [100, 100, 100, 100, 100, 10] {
            reading.record(Some(ms));
        }
        // Six samples, five kept: (100*4 + 10) / 5 = 82
        assert_eq!(reading.ms, Some(82));
    }

    #[test]
    fn disabled_probe_reports_nothing() {
        let state = State::new(("1.1.1.1".into(), 443));
        assert!(state.snapshot().is_some());
        state.enabled.store(false, Ordering::Relaxed);
        assert!(state.snapshot().is_none());
    }

    /// Hits the real network, so it is ignored by default: run it by hand with
    /// `cargo test ping::tests::cloudflare -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn cloudflare_answers_in_a_sane_time() {
        for _ in 0..3 {
            let ms = measure(DEFAULT_TARGET, DEFAULT_PORT, DEFAULT_TIMEOUT);
            println!("probe to {DEFAULT_TARGET}:{DEFAULT_PORT} -> {ms:?} ms");
            assert!(ms.is_some(), "1.1.1.1:443 should answer");
            std::thread::sleep(Duration::from_millis(250));
        }
    }

    #[test]
    fn localhost_answers_when_something_listens() {
        // Port 1430 is served by the screenshot harness; if nothing is listening
        // the probe must still return cleanly rather than hang.
        let started = Instant::now();
        let _ = measure("127.0.0.1", 1430, Duration::from_millis(300));
        assert!(started.elapsed() < Duration::from_secs(2));
    }
}
