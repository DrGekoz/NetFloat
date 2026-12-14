//! GPU utilisation from Windows performance counters.
//!
//! `\GPU Engine(*)\Utilization Percentage` is the counter Task Manager reads. It
//! is vendor-neutral (NVIDIA, AMD and Intel all publish it through WDDM) and
//! needs no elevation. Rows are per process *and* per engine, so the number shown
//! is the busiest engine's summed utilisation: adding every engine together
//! across 3D, copy and video decode would happily report 240%.

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;

    use windows_sys::Win32::System::Performance::{
        PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
        PdhOpenQueryW, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY,
    };

    const COUNTER_PATH: &str = "\\GPU Engine(*)\\Utilization Percentage";

    pub struct GpuSampler {
        query: PDH_HQUERY,
        counter: PDH_HCOUNTER,
        buffer: Vec<u8>,
        armed: bool,
    }

    impl GpuSampler {
        pub fn new() -> Option<Self> {
            let mut query: PDH_HQUERY = std::ptr::null_mut();
            let status = unsafe { PdhOpenQueryW(std::ptr::null(), 0, &mut query) };
            if status != 0 {
                eprintln!("netfloat: could not open a performance query (0x{status:08x})");
                return None;
            }

            let path = wide(COUNTER_PATH);
            let mut counter: PDH_HCOUNTER = std::ptr::null_mut();
            let status =
                unsafe { PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) };
            if status != 0 {
                eprintln!("netfloat: GPU counters unavailable (0x{status:08x})");
                unsafe { PdhCloseQuery(query) };
                return None;
            }

            Some(Self {
                query,
                counter,
                buffer: Vec::new(),
                armed: false,
            })
        }

        /// Busiest engine's utilisation, 0..=100. `None` means "no sample yet".
        pub fn poll(&mut self) -> Option<f64> {
            let status = unsafe { PdhCollectQueryData(self.query) };
            if status != 0 {
                return None;
            }

            // The first collect only arms a rate counter; the first read is zero.
            if !self.armed {
                self.armed = true;
                return None;
            }

            let mut size: u32 = 0;
            let mut count: u32 = 0;
            unsafe {
                PdhGetFormattedCounterArrayW(
                    self.counter,
                    PDH_FMT_DOUBLE,
                    &mut size,
                    &mut count,
                    std::ptr::null_mut(),
                );
            }
            if size == 0 || count == 0 {
                return Some(0.0);
            }

            if self.buffer.len() < size as usize {
                self.buffer.resize(size as usize, 0);
            }

            let status = unsafe {
                PdhGetFormattedCounterArrayW(
                    self.counter,
                    PDH_FMT_DOUBLE,
                    &mut size,
                    &mut count,
                    self.buffer.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W,
                )
            };
            if status != 0 || count == 0 {
                return Some(0.0);
            }

            let items = unsafe {
                std::slice::from_raw_parts(
                    self.buffer.as_ptr() as *const PDH_FMT_COUNTERVALUE_ITEM_W,
                    count as usize,
                )
            };

            // Sum per engine type, then report the busiest one.
            let mut busiest: f64 = 0.0;
            let mut engines: Vec<(String, f64)> = Vec::new();
            for item in items {
                if item.FmtValue.CStatus != 0 {
                    continue;
                }
                let value = unsafe { item.FmtValue.Anonymous.doubleValue };
                if !value.is_finite() || value <= 0.0 {
                    continue;
                }
                let engine = engine_type(item.szName);
                match engines.iter_mut().find(|(name, _)| *name == engine) {
                    Some((_, total)) => *total += value,
                    None => engines.push((engine, value)),
                }
            }
            for (_, total) in engines {
                busiest = busiest.max(total);
            }

            Some(busiest.clamp(0.0, 100.0))
        }
    }

    impl Drop for GpuSampler {
        fn drop(&mut self) {
            unsafe { PdhCloseQuery(self.query) };
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Instance names look like `pid_1234_luid_0x0000_0x0000F0AF_phys_0_eng_0_engtype_3D`.
    fn engine_type(name: *const u16) -> String {
        if name.is_null() {
            return "unknown".into();
        }
        let mut length = 0;
        while unsafe { *name.add(length) } != 0 {
            length += 1;
        }
        let text = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(name, length) });
        text.rsplit("engtype_")
            .next()
            .unwrap_or("unknown")
            .to_string()
    }

    // Keeps the c_void import honest on older windows-sys versions.
    #[allow(dead_code)]
    fn _pointer_type(_: *mut c_void) {}
}

#[cfg(windows)]
pub use imp::GpuSampler;

#[cfg(not(windows))]
pub struct GpuSampler;

#[cfg(not(windows))]
impl GpuSampler {
    pub fn new() -> Option<Self> {
        None
    }
    pub fn poll(&mut self) -> Option<f64> {
        None
    }
}
