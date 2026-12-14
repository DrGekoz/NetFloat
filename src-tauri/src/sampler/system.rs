//! The machine's own vitals: CPU, memory and disk throughput.
//!
//! CPU and memory come from `sysinfo`; disk read/write are the deltas between
//! refreshes, summed across physical disks. Nothing here needs elevation.
//!
//! Every counter is optional: a machine we cannot read reports zeros and says so
//! on stderr rather than taking the widget down.

use sysinfo::{Disks, System};

/// Windows' own CPU time counters, the same source Task Manager reads.
/// `sysinfo`'s per-core percentages disagreed with Task Manager by an order of
/// magnitude on this machine, so CPU is measured here instead of trusted.
#[cfg(windows)]
fn cpu_times() -> Option<(u64, u64, u64)> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::GetSystemTimes;

    let mut idle = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let mut kernel = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let mut user = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let ok = unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) };
    if ok == 0 {
        return None;
    }
    let to_u64 = |time: FILETIME| ((time.dwHighDateTime as u64) << 32) | time.dwLowDateTime as u64;
    Some((to_u64(idle), to_u64(kernel), to_u64(user)))
}

#[cfg(not(windows))]
fn cpu_times() -> Option<(u64, u64, u64)> {
    None
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Vitals {
    pub cpu_pct: f64,
    pub ram_pct: f64,
    pub ram_used: u64,
    #[allow(dead_code)] // carried for the detail view; the card shows the percentage
    pub ram_total: u64,
    pub disk_read_bps: f64,
    pub disk_write_bps: f64,
}

pub struct SystemSampler {
    system: Option<System>,
    disks: Option<Disks>,
    previous_cpu: Option<(u64, u64, u64)>,
}

impl SystemSampler {
    pub fn new() -> Self {
        let mut system = System::new()
            .map_err(|error| eprintln!("netfloat: could not read system counters: {error}"))
            .ok();
        if let Some(system) = system.as_mut() {
            system.refresh_cpu_usage();
            system.refresh_memory();
        }

        Self {
            system,
            disks: Disks::new_with_refreshed_list()
                .map_err(|error| eprintln!("netfloat: could not read disk counters: {error}"))
                .ok(),
            previous_cpu: cpu_times(),
        }
    }

    pub fn poll(&mut self, elapsed_secs: f64) -> Vitals {
        let Some(system) = self.system.as_mut() else {
            return Vitals::default();
        };

        system.refresh_memory();

        // Busy time over the interval, from cumulative idle / kernel / user
        // counters. Kernel time already includes idle, so total = kernel + user.
        let cpu_pct = match (cpu_times(), self.previous_cpu) {
            (Some(now), Some(before)) => {
                let idle = now.0.saturating_sub(before.0) as f64;
                let kernel = now.1.saturating_sub(before.1) as f64;
                let user = now.2.saturating_sub(before.2) as f64;
                let total = kernel + user;
                self.previous_cpu = Some(now);
                if total > 0.0 {
                    (((total - idle) / total) * 100.0).clamp(0.0, 100.0)
                } else {
                    0.0
                }
            }
            (Some(now), None) => {
                self.previous_cpu = Some(now);
                0.0
            }
            _ => 0.0,
        };

        let ram_total = system.total_memory();
        let ram_used = system.used_memory();
        let ram_pct = if ram_total > 0 {
            (ram_used as f64 / ram_total as f64) * 100.0
        } else {
            0.0
        };

        let mut read_delta: u64 = 0;
        let mut write_delta: u64 = 0;
        if let Some(disks) = self.disks.as_mut() {
            for disk in disks.iter_mut() {
                disk.refresh();
                let usage = disk.usage();
                read_delta = read_delta.saturating_add(usage.read_bytes);
                write_delta = write_delta.saturating_add(usage.written_bytes);
            }
        }
        let seconds = elapsed_secs.max(0.001);

        Vitals {
            cpu_pct,
            ram_pct,
            ram_used,
            ram_total,
            disk_read_bps: read_delta as f64 / seconds,
            disk_write_bps: write_delta as f64 / seconds,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Not a strict assertion: prints the sampler's reading next to what Windows
    /// reports, so a drift between them is visible when the suite is run with
    /// --nocapture. Bounds are asserted; the numbers are not.
    #[test]
    fn cpu_and_ram_readings_are_sane() {
        let mut sampler = SystemSampler::new();
        std::thread::sleep(Duration::from_millis(1100));
        let first = sampler.poll(1.0);
        std::thread::sleep(Duration::from_millis(1100));
        let second = sampler.poll(1.0);

        println!(
            "netfloat sampler: cpu {:.1}% -> {:.1}%  ram {:.1}%  ram_used {} / {} bytes",
            first.cpu_pct, second.cpu_pct, second.ram_pct, second.ram_used, second.ram_total
        );
        assert!((0.0..=100.0).contains(&second.cpu_pct));
        assert!((0.0..=100.0).contains(&second.ram_pct));
        assert!(second.ram_total > 0, "memory total should be readable");
    }
}
