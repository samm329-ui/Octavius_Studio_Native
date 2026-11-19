// Minimal PDH FFI: no new crate dependency.
use super::{state, GpuEngine};

    // â”€â”€ Minimal PDH bindings: no new crate dependency â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
    #[repr(C)]
    union FmtData {
        double_value: f64,
        large_value: i64,
        long_value: i32,
    }
    #[repr(C)]
    struct FmtCounterValue {
        status: i32,
        data: FmtData,
    }

    #[link(name = "pdh")]
    extern "system" {
        fn PdhOpenQueryW(data_source: *const u16, user_data: usize, query: *mut isize) -> i32;
        fn PdhCloseQuery(query: isize) -> i32;
        fn PdhExpandWildCardPathW(
            data_source: *const u16,
            wildcard: *const u16,
            expanded: *mut u16,
            size: *mut u32,
            flags: u32,
        ) -> i32;
        fn PdhAddCounterW(query: isize, path: *const u16, user_data: usize, counter: *mut isize)
            -> i32;
        fn PdhCollectQueryData(query: isize) -> i32;
        fn PdhGetFormattedCounterValue(
            counter: isize,
            format: u32,
            reserved: *mut u32,
            value: *mut FmtCounterValue,
        ) -> i32;
    }

    const PDH_FMT_DOUBLE: u32 = 0x0200;
    const PDH_SUCCESS: i32 = 0;
    /// PDH_MORE_DATA is an HRESULT-style value (0x800007D2), not Win32 ERROR_MORE_DATA.
    const PDH_MORE_DATA: i32 = 0x8000_07D2u32 as i32;

    struct NamedCounter {
        counter: isize,
        instance: String,
        class: String,
        pid: Option<u32>,
    }

    pub struct PdhReader {
        query: isize,
        gpu: Vec<NamedCounter>,
        cores: Vec<NamedCounter>,
    }

    impl PdhReader {
        pub fn new() -> Option<Self> {
            let mut query = 0isize;
            if unsafe { PdhOpenQueryW(std::ptr::null(), 0, &mut query) } != PDH_SUCCESS {
                return None;
            }
            let gpu_paths = expand(r"\GPU Engine(*)\Utilization Percentage".into());
            let core_paths = expand(r"\Processor(*)\% Processor Time".into());
            let mut gpu = Vec::new();
            let mut cores = Vec::new();
            for path in &gpu_paths {
                let mut counter = 0isize;
                let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
                if unsafe { PdhAddCounterW(query, wide.as_ptr(), 0, &mut counter) } == PDH_SUCCESS {
                    let (class, pid) = parse_engine(path);
                    gpu.push(NamedCounter {
                        counter,
                        instance: path.clone(),
                        class,
                        pid,
                    });
                }
            }
            for path in &core_paths {
                let mut counter = 0isize;
                let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
                if unsafe { PdhAddCounterW(query, wide.as_ptr(), 0, &mut counter) } == PDH_SUCCESS {
                    cores.push(NamedCounter {
                        counter,
                        instance: path.clone(),
                        class: "Processor".into(),
                        pid: None,
                    });
                }
            }
            let mut reader = Self { query, gpu, cores };
            reader.collect();
            Some(reader)
        }

        fn collect(&mut self) {
            unsafe { PdhCollectQueryData(self.query) };
        }

        pub(super) fn sample_gpu(&mut self) -> Vec<GpuEngine> {
            self.collect();
            self.gpu
                .iter()
                .map(|c| GpuEngine {
                    instance: c.instance.clone(),
                    engine_class: c.class.clone(),
                    pid: c.pid,
                    utilization_percent: value(c.counter),
                })
                .collect()
        }

        pub(super) fn sample_cpu_cores(&mut self) -> Vec<Option<f64>> {
            self.cores.iter().map(|c| value(c.counter)).collect()
        }
    }

    impl Drop for PdhReader {
        fn drop(&mut self) {
            unsafe { PdhCloseQuery(self.query) };
        }
    }

    fn value(counter: isize) -> Option<f64> {
        let mut raw = FmtCounterValue {
            status: 0,
            data: FmtData { double_value: 0.0 },
        };
        if unsafe { PdhGetFormattedCounterValue(counter, PDH_FMT_DOUBLE, std::ptr::null_mut(), &mut raw) }
            != PDH_SUCCESS
        {
            return None;
        }
        let v = unsafe { raw.data.double_value };
        if v.is_finite() && v >= 0.0 { Some(v) } else { None }
    }

    fn expand(wildcard: String) -> Vec<String> {
        let wide: Vec<u16> = wildcard.encode_utf16().chain(std::iter::once(0)).collect();
        let mut size = 0u32;
        let rc = unsafe {
            PdhExpandWildCardPathW(
                std::ptr::null(),
                wide.as_ptr(),
                std::ptr::null_mut(),
                &mut size,
                0,
            )
        };
        if rc != PDH_MORE_DATA && rc != PDH_SUCCESS || size == 0 {
            return Vec::new();
        }
        let mut buffer = vec![0u16; size as usize];
        let rc = unsafe {
            PdhExpandWildCardPathW(
                std::ptr::null(),
                wide.as_ptr(),
                buffer.as_mut_ptr(),
                &mut size,
                0,
            )
        };
        if rc != PDH_SUCCESS {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut current = Vec::new();
        for unit in buffer {
            if unit == 0 {
                if !current.is_empty() {
                    out.push(String::from_utf16_lossy(&current));
                    current.clear();
                }
            } else {
                current.push(unit);
            }
        }
        out
    }

    fn parse_engine(path: &str) -> (String, Option<u32>) {
        let class = path
            .split("engtype_")
            .nth(1)
            .and_then(|rest| rest.split(')').next())
            .unwrap_or("unknown")
            .trim_end_matches('_')
            .to_string();
        let pid = path
            .split("pid_")
            .nth(1)
            .and_then(|rest| {
                let digits: String = rest
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect();
                digits.parse::<u32>().ok()
            });
        (class, pid)
    }

    #[cfg(test)]
    mod tests {
        use super::parse_engine;
        #[test]
        fn parses_gpu_engine_instance() {
            let p = r"\GPU Engine(pid_1234engtype_3D)\Utilization Percentage";
            assert_eq!(parse_engine(p).0, "3D");
            assert_eq!(parse_engine(p).1, Some(1234));
        }
        #[test]
        fn parses_pid_with_luid_suffix() {
            let p = r"\\JISHU\GPU Engine(pid_11552_luid_0x00000000_0x0000F68B_phys_0_eng_0_engtype_3D)\Utilization Percentage";
            assert_eq!(parse_engine(p).0, "3D");
            assert_eq!(parse_engine(p).1, Some(11552));
        }
        #[test]
        fn parses_unknown_engine_class_without_pid() {
            let p = r"\GPU Engine(engtype_VideoDecode)\Utilization Percentage";
            assert_eq!(parse_engine(p).0, "VideoDecode");
            assert_eq!(parse_engine(p).1, None);
        }
    }
