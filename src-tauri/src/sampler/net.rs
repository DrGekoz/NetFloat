//! Network counters, read from the OS through `sysinfo`'s Networks table.
//!
//! Only physical adapters count. Loopback, VPN tunnels and virtual switch
//! adapters are excluded so the numbers are not double-counted.

use sysinfo::Networks;

/// Name fragments that identify an adapter we never want to count.
const SKIP: [&str; 11] = [
    "loopback",
    "vpn",
    "tap",
    "tun",
    "wintun",
    "wireguard",
    "docker",
    "virtualbox",
    "vmware",
    "hyper-v",
    "vethernet",
];

pub struct NetSampler {
    networks: Option<Networks>,
}

impl NetSampler {
    pub fn new() -> Self {
        // If the counter table cannot be read we keep the widget alive and report
        // zero rather than taking the whole app down with it.
        let networks = Networks::new_with_refreshed_list()
            .map_err(|error| eprintln!("netfloat: could not read network counters: {error}"))
            .ok();
        Self { networks }
    }

    /// Bytes per second in each direction since the previous call.
    pub fn poll(&mut self, elapsed_secs: f64) -> (f64, f64) {
        let Some(networks) = self.networks.as_mut() else {
            return (0.0, 0.0);
        };
        networks.refresh(true);

        let mut down: u64 = 0;
        let mut up: u64 = 0;
        for (name, data) in networks.iter() {
            if !is_physical(&name.to_string_lossy()) {
                continue;
            }
            down = down.saturating_add(data.received());
            up = up.saturating_add(data.transmitted());
        }

        let seconds = elapsed_secs.max(0.001);
        (down as f64 / seconds, up as f64 / seconds)
    }
}

fn is_physical(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    !SKIP.iter().any(|fragment| lower.contains(fragment))
}

#[cfg(test)]
mod tests {
    use super::is_physical;

    #[test]
    fn physical_adapters_count() {
        assert!(is_physical("Ethernet"));
        assert!(is_physical("Wi-Fi"));
        assert!(is_physical("Ethernet 2"));
    }

    #[test]
    fn virtual_and_tunnel_adapters_do_not() {
        assert!(!is_physical("Loopback Pseudo-Interface 1"));
        assert!(!is_physical("vEthernet (Default Switch)"));
        assert!(!is_physical("TAP-Windows Adapter V9"));
        assert!(!is_physical("WireGuard Tunnel"));
        assert!(!is_physical("Docker0"));
    }
}
