use std::collections::VecDeque;

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const MAX_HISTORY: usize = 240;

#[derive(Debug, Clone, Default)]
pub struct MetricsSnapshot {
    pub cpu_history: VecDeque<f64>,
    pub cpu_freq_ghz: Option<f64>,
    pub gpu_history: VecDeque<f64>,
    pub gpu_freq_mhz: Option<u32>,
    pub gpu_max_freq_mhz: Option<u32>,
    pub gpu_label: Option<String>,
}

impl MetricsSnapshot {
    pub fn latest_cpu(&self) -> Option<f64> {
        self.cpu_history.back().copied()
    }

    pub fn latest_gpu(&self) -> Option<f64> {
        self.gpu_history.back().copied()
    }

    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn push_cpu(&mut self, pct: f64) {
        push_capped(&mut self.cpu_history, pct.clamp(0.0, 100.0));
    }

    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn push_gpu(&mut self, pct: f64) {
        push_capped(&mut self.gpu_history, pct.clamp(0.0, 100.0));
    }
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn push_capped(buf: &mut VecDeque<f64>, value: f64) {
    if buf.len() >= MAX_HISTORY {
        buf.pop_front();
    }
    buf.push_back(value);
}

/// Parses the aggregate `cpu ...` line from `/proc/stat`, returning `(total_jiffies, idle_jiffies)`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn parse_proc_stat_cpu(content: &str) -> Option<(u64, u64)> {
    let line = content.lines().find(|l| l.starts_with("cpu "))?;
    let mut nums = line
        .split_whitespace()
        .skip(1)
        .filter_map(|tok| tok.parse::<u64>().ok());

    let user = nums.next()?;
    let nice = nums.next()?;
    let system = nums.next()?;
    let idle = nums.next()?;
    let iowait = nums.next().unwrap_or(0);
    let irq = nums.next().unwrap_or(0);
    let softirq = nums.next().unwrap_or(0);
    let steal = nums.next().unwrap_or(0);

    let idle_all = idle.saturating_add(iowait);
    let total = user
        .saturating_add(nice)
        .saturating_add(system)
        .saturating_add(idle_all)
        .saturating_add(irq)
        .saturating_add(softirq)
        .saturating_add(steal);
    Some((total, idle_all))
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn compute_cpu_usage_pct(prev: (u64, u64), cur: (u64, u64)) -> Option<f64> {
    let delta_total = cur.0.saturating_sub(prev.0);
    if delta_total == 0 {
        return None;
    }
    let delta_idle = cur.1.saturating_sub(prev.1).min(delta_total);
    let busy = delta_total - delta_idle;
    Some((busy as f64 / delta_total as f64 * 100.0).clamp(0.0, 100.0))
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const MIN_RC6_ELAPSED_MS: f64 = 50.0;

/// Computes Intel i915 GPU busy percentage from two `rc6_residency_ms` readings.
/// Returns `None` when the sampling interval is too short (< 50 ms) to avoid 1 ms
/// quantization spikes.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn compute_rc6_busy_pct(prev_rc6_ms: u64, cur_rc6_ms: u64, elapsed_ms: f64) -> Option<f64> {
    if elapsed_ms < MIN_RC6_ELAPSED_MS {
        return None;
    }
    let delta_rc6 = cur_rc6_ms.saturating_sub(prev_rc6_ms) as f64;
    let idle_ratio = (delta_rc6 / elapsed_ms).clamp(0.0, 1.0);
    Some((1.0 - idle_ratio) * 100.0)
}

/// Parses Linux `amdgpu` `pp_dpm_sclk` sysfs output, returning `(active_mhz, max_mhz)`.
///
/// Example input:
/// ```text
/// 0: 300Mhz
/// 1: 1200Mhz *
/// 2: 2400Mhz
/// ```
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn parse_amd_pp_dpm_sclk(content: &str) -> (Option<u32>, Option<u32>) {
    let mut active: Option<u32> = None;
    let mut max_mhz: Option<u32> = None;

    for line in content.lines() {
        let trimmed = line.trim();
        let Some((_, rest)) = trimmed.split_once(':') else {
            continue;
        };
        let is_active = rest.trim_end().ends_with('*');
        let freq_token = rest
            .trim()
            .trim_end_matches('*')
            .trim()
            .trim_end_matches("Mhz")
            .trim_end_matches("MHz")
            .trim();
        let Ok(mhz) = freq_token.parse::<u32>() else {
            continue;
        };
        max_mhz = Some(max_mhz.map_or(mhz, |m| m.max(mhz)));
        if is_active {
            active = Some(mhz);
        }
    }
    (active, max_mhz)
}

pub struct MetricsCollector {
    snapshot: MetricsSnapshot,
    #[cfg(target_os = "linux")]
    prev_cpu: Option<(u64, u64)>,
    #[cfg(target_os = "linux")]
    gpu_source: Option<linux::GpuSource>,
}

impl MetricsCollector {
    pub fn new() -> Self {
        #[cfg(target_os = "linux")]
        {
            let prev_cpu = linux::read_proc_stat_cpu();
            let gpu_source = linux::detect_gpu_source();
            let mut snapshot = MetricsSnapshot::default();
            if let Some(ref src) = gpu_source {
                snapshot.gpu_label = Some(src.label().to_string());
            }
            Self {
                snapshot,
                prev_cpu,
                gpu_source,
            }
        }

        #[cfg(not(target_os = "linux"))]
        {
            Self {
                snapshot: MetricsSnapshot::default(),
            }
        }
    }

    pub fn sample(&mut self) {
        #[cfg(target_os = "linux")]
        {
            if let Some(cur_cpu) = linux::read_proc_stat_cpu() {
                if let Some(prev) = self.prev_cpu
                    && let Some(pct) = compute_cpu_usage_pct(prev, cur_cpu)
                {
                    self.snapshot.push_cpu(pct);
                }
                self.prev_cpu = Some(cur_cpu);
            }
            self.snapshot.cpu_freq_ghz = linux::read_cpu_avg_freq_ghz();

            if let Some(ref mut src) = self.gpu_source {
                let sample = src.sample();
                if let Some(pct) = sample.usage_pct {
                    self.snapshot.push_gpu(pct);
                }
                self.snapshot.gpu_freq_mhz = sample.freq_mhz;
                self.snapshot.gpu_max_freq_mhz = sample.max_freq_mhz;
            }
        }
    }

    pub fn snapshot(&self) -> &MetricsSnapshot {
        &self.snapshot
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::{compute_rc6_busy_pct, parse_amd_pp_dpm_sclk, parse_proc_stat_cpu};
    use std::ffi::{c_uint, c_void};
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::time::Instant;

    pub(super) fn read_proc_stat_cpu() -> Option<(u64, u64)> {
        let content = fs::read_to_string("/proc/stat").ok()?;
        parse_proc_stat_cpu(&content)
    }

    pub(super) fn read_cpu_avg_freq_ghz() -> Option<f64> {
        let entries = fs::read_dir("/sys/devices/system/cpu").ok()?;
        let mut sum_khz = 0.0_f64;
        let mut count = 0_u32;

        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name_str) = name.to_str() else {
                continue;
            };
            if !name_str
                .strip_prefix("cpu")
                .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
            {
                continue;
            }
            let freq_path = entry.path().join("cpufreq/scaling_cur_freq");
            if let Ok(raw) = fs::read_to_string(freq_path)
                && let Ok(khz) = raw.trim().parse::<f64>()
            {
                sum_khz += khz;
                count += 1;
            }
        }

        if count > 0 {
            Some((sum_khz / f64::from(count)) / 1_000_000.0)
        } else {
            None
        }
    }

    pub(super) struct GpuSample {
        pub usage_pct: Option<f64>,
        pub freq_mhz: Option<u32>,
        pub max_freq_mhz: Option<u32>,
    }

    pub(super) enum GpuSource {
        NvidiaNvml(NvmlHandle),
        AmdGpu {
            busy_path: PathBuf,
            sclk_path: Option<PathBuf>,
        },
        IntelI915 {
            rc6_path: Option<PathBuf>,
            act_freq_path: Option<PathBuf>,
            max_freq_path: Option<PathBuf>,
            prev_rc6: Option<(u64, Instant)>,
        },
    }

    impl GpuSource {
        pub(super) fn label(&self) -> &'static str {
            match self {
                Self::NvidiaNvml(_) => "NVIDIA",
                Self::AmdGpu { .. } => "AMD",
                Self::IntelI915 { .. } => "Intel",
            }
        }

        pub(super) fn sample(&mut self) -> GpuSample {
            match self {
                Self::NvidiaNvml(nvml) => nvml.sample(),
                Self::AmdGpu {
                    busy_path,
                    sclk_path,
                } => {
                    let usage_pct = read_f64(busy_path).map(|v| v.clamp(0.0, 100.0));
                    let (freq_mhz, max_freq_mhz) = sclk_path
                        .as_deref()
                        .and_then(|p| fs::read_to_string(p).ok())
                        .map(|s| parse_amd_pp_dpm_sclk(&s))
                        .unwrap_or((None, None));
                    GpuSample {
                        usage_pct,
                        freq_mhz,
                        max_freq_mhz,
                    }
                }
                Self::IntelI915 {
                    rc6_path,
                    act_freq_path,
                    max_freq_path,
                    prev_rc6,
                } => {
                    let freq_mhz = act_freq_path.as_deref().and_then(read_u32);
                    let max_freq_mhz = max_freq_path.as_deref().and_then(read_u32);

                    let mut usage_pct = None;
                    if let Some(path) = rc6_path.as_deref()
                        && let Some(cur_rc6) = read_u64(path)
                    {
                        let now = Instant::now();
                        match *prev_rc6 {
                            Some((prev_ms, prev_at)) => {
                                let elapsed_ms =
                                    now.duration_since(prev_at).as_secs_f64() * 1000.0;
                                if let Some(pct) = compute_rc6_busy_pct(prev_ms, cur_rc6, elapsed_ms)
                                {
                                    usage_pct = Some(pct);
                                    *prev_rc6 = Some((cur_rc6, now));
                                }
                            }
                            None => *prev_rc6 = Some((cur_rc6, now)),
                        }
                    } else if let (Some(act), Some(max)) = (freq_mhz, max_freq_mhz)
                        && max > 0
                    {
                        usage_pct = Some((f64::from(act) / f64::from(max) * 100.0).clamp(0.0, 100.0));
                    }

                    GpuSample {
                        usage_pct,
                        freq_mhz,
                        max_freq_mhz,
                    }
                }
            }
        }
    }

    pub(super) fn detect_gpu_source() -> Option<GpuSource> {
        if let Some(nvml) = NvmlHandle::try_open() {
            return Some(GpuSource::NvidiaNvml(nvml));
        }

        let mut cards: Vec<PathBuf> = fs::read_dir("/sys/class/drm")
            .ok()?
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .and_then(|s| s.strip_prefix("card"))
                    .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
            })
            .collect();
        cards.sort();

        for card in cards {
            let amd_busy = card.join("device/gpu_busy_percent");
            if amd_busy.is_file() {
                let sclk_path = first_existing(&[card.join("device/pp_dpm_sclk")]);
                return Some(GpuSource::AmdGpu {
                    busy_path: amd_busy,
                    sclk_path,
                });
            }

            let rc6_path = first_existing(&[
                card.join("gt/gt0/rc6_residency_ms"),
                card.join("power/rc6_residency_ms"),
            ]);
            let act_freq_path = first_existing(&[
                card.join("device/tile0/gt0/freq0/act_freq"),
                card.join("gt/gt0/rps_act_freq_mhz"),
                card.join("gt_act_freq_mhz"),
                card.join("gt_cur_freq_mhz"),
            ]);
            let max_freq_path = first_existing(&[
                card.join("device/tile0/gt0/freq0/max_freq"),
                card.join("gt/gt0/rps_max_freq_mhz"),
                card.join("gt_max_freq_mhz"),
            ]);

            if rc6_path.is_some() || act_freq_path.is_some() {
                let prev_rc6 = rc6_path
                    .as_deref()
                    .and_then(read_u64)
                    .map(|ms| (ms, Instant::now()));
                return Some(GpuSource::IntelI915 {
                    rc6_path,
                    act_freq_path,
                    max_freq_path,
                    prev_rc6,
                });
            }
        }
        None
    }

    const NVML_SUCCESS: c_uint = 0;
    const NVML_CLOCK_GRAPHICS: c_uint = 0;

    #[repr(C)]
    struct NvmlUtilization {
        gpu: c_uint,
        memory: c_uint,
    }

    type NvmlInitFn = unsafe extern "C" fn() -> c_uint;
    type NvmlShutdownFn = unsafe extern "C" fn() -> c_uint;
    type NvmlDeviceCountFn = unsafe extern "C" fn(*mut c_uint) -> c_uint;
    type NvmlDeviceByIndexFn = unsafe extern "C" fn(c_uint, *mut *mut c_void) -> c_uint;
    type NvmlUtilRatesFn = unsafe extern "C" fn(*mut c_void, *mut NvmlUtilization) -> c_uint;
    type NvmlClockInfoFn = unsafe extern "C" fn(*mut c_void, c_uint, *mut c_uint) -> c_uint;

    /// Dynamically loads `libnvidia-ml.so.1` (NVML) at runtime so NVIDIA GPUs work
    /// in-process with zero compile-time dependency on NVIDIA libraries.
    pub(super) struct NvmlHandle {
        lib: *mut c_void,
        device: *mut c_void,
        shutdown: NvmlShutdownFn,
        get_util: NvmlUtilRatesFn,
        get_clock: Option<NvmlClockInfoFn>,
        get_max_clock: Option<NvmlClockInfoFn>,
    }

    impl NvmlHandle {
        fn try_open() -> Option<Self> {
            // SAFETY: Standard POSIX `dlopen`/`dlsym` calls against constant NUL-terminated names.
            unsafe {
                let lib = libc::dlopen(c"libnvidia-ml.so.1".as_ptr(), libc::RTLD_LAZY);
                if lib.is_null() {
                    return None;
                }

                let init: NvmlInitFn = match load_sym(lib, c"nvmlInit_v2") {
                    Some(f) => f,
                    None => {
                        libc::dlclose(lib);
                        return None;
                    }
                };
                let shutdown: NvmlShutdownFn = match load_sym(lib, c"nvmlShutdown") {
                    Some(f) => f,
                    None => {
                        libc::dlclose(lib);
                        return None;
                    }
                };
                let get_count: NvmlDeviceCountFn = match load_sym(lib, c"nvmlDeviceGetCount_v2") {
                    Some(f) => f,
                    None => {
                        libc::dlclose(lib);
                        return None;
                    }
                };
                let get_handle: NvmlDeviceByIndexFn =
                    match load_sym(lib, c"nvmlDeviceGetHandleByIndex_v2") {
                        Some(f) => f,
                        None => {
                            libc::dlclose(lib);
                            return None;
                        }
                    };
                let get_util: NvmlUtilRatesFn =
                    match load_sym(lib, c"nvmlDeviceGetUtilizationRates") {
                        Some(f) => f,
                        None => {
                            libc::dlclose(lib);
                            return None;
                        }
                    };
                let get_clock: Option<NvmlClockInfoFn> = load_sym(lib, c"nvmlDeviceGetClockInfo");
                let get_max_clock: Option<NvmlClockInfoFn> =
                    load_sym(lib, c"nvmlDeviceGetMaxClockInfo");

                if init() != NVML_SUCCESS {
                    libc::dlclose(lib);
                    return None;
                }

                let mut count: c_uint = 0;
                let mut device: *mut c_void = std::ptr::null_mut();
                if get_count(&mut count) != NVML_SUCCESS
                    || count == 0
                    || get_handle(0, &mut device) != NVML_SUCCESS
                    || device.is_null()
                {
                    shutdown();
                    libc::dlclose(lib);
                    return None;
                }

                Some(Self {
                    lib,
                    device,
                    shutdown,
                    get_util,
                    get_clock,
                    get_max_clock,
                })
            }
        }

        fn sample(&self) -> GpuSample {
            // SAFETY: `self.device` and function pointers are valid while `self.lib` is loaded.
            unsafe {
                let mut util = NvmlUtilization { gpu: 0, memory: 0 };
                let usage_pct = if (self.get_util)(self.device, &mut util) == NVML_SUCCESS {
                    Some(f64::from(util.gpu).clamp(0.0, 100.0))
                } else {
                    None
                };

                let freq_mhz = self.get_clock.and_then(|f| {
                    let mut mhz: c_uint = 0;
                    (f(self.device, NVML_CLOCK_GRAPHICS, &mut mhz) == NVML_SUCCESS).then_some(mhz)
                });
                let max_freq_mhz = self.get_max_clock.and_then(|f| {
                    let mut mhz: c_uint = 0;
                    (f(self.device, NVML_CLOCK_GRAPHICS, &mut mhz) == NVML_SUCCESS).then_some(mhz)
                });

                GpuSample {
                    usage_pct,
                    freq_mhz,
                    max_freq_mhz,
                }
            }
        }
    }

    impl Drop for NvmlHandle {
        fn drop(&mut self) {
            // SAFETY: Balances `nvmlInit_v2` and `dlopen` from `try_open`.
            unsafe {
                (self.shutdown)();
                libc::dlclose(self.lib);
            }
        }
    }

    unsafe fn load_sym<T: Copy>(lib: *mut c_void, name: &std::ffi::CStr) -> Option<T> {
        // SAFETY: Caller guarantees `lib` is a valid `dlopen` handle and `T` matches the symbol's C ABI.
        let sym = unsafe { libc::dlsym(lib, name.as_ptr()) };
        if sym.is_null() {
            None
        } else {
            Some(unsafe { std::mem::transmute_copy(&sym) })
        }
    }

    fn first_existing(paths: &[PathBuf]) -> Option<PathBuf> {
        paths.iter().find(|p| p.is_file()).cloned()
    }

    fn read_u64(path: &Path) -> Option<u64> {
        fs::read_to_string(path).ok()?.trim().parse().ok()
    }

    fn read_u32(path: &Path) -> Option<u32> {
        fs::read_to_string(path).ok()?.trim().parse().ok()
    }

    fn read_f64(path: &Path) -> Option<f64> {
        fs::read_to_string(path).ok()?.trim().parse().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_proc_stat_and_computes_cpu_usage() {
        let s1 = "cpu  100 0 50 850 0 0 0 0 0 0\ncpu0 50 0 25 425 0 0 0 0 0 0\n";
        let s2 = "cpu  130 0 70 900 0 0 0 0 0 0\n";
        let p1 = parse_proc_stat_cpu(s1).unwrap();
        let p2 = parse_proc_stat_cpu(s2).unwrap();
        // delta_total = 100, delta_idle = 50 -> 50% busy
        let pct = compute_cpu_usage_pct(p1, p2).unwrap();
        assert!((pct - 50.0).abs() < 1e-6);
    }

    #[test]
    fn computes_intel_rc6_gpu_busy_pct() {
        // 750ms in RC6 out of 1000ms elapsed -> 25% busy
        let pct = compute_rc6_busy_pct(1000, 1750, 1000.0).unwrap();
        assert!((pct - 25.0).abs() < 1e-6);

        // Full RC6 -> 0% busy
        let idle = compute_rc6_busy_pct(1000, 2000, 1000.0).unwrap();
        assert!(idle.abs() < 1e-6);

        // Zero RC6 delta -> 100% busy
        let full = compute_rc6_busy_pct(1000, 1000, 1000.0).unwrap();
        assert!((full - 100.0).abs() < 1e-6);

        // Too-short / non-positive intervals return None; overshoot clamps to 0%
        assert_eq!(compute_rc6_busy_pct(1000, 1100, 0.0), None);
        assert_eq!(compute_rc6_busy_pct(1000, 1100, -5.0), None);
        assert_eq!(compute_rc6_busy_pct(1000, 1000, 10.0), None);
        assert_eq!(compute_rc6_busy_pct(1000, 1000, 49.9), None);
        assert!(compute_rc6_busy_pct(1000, 2500, 1000.0).unwrap().abs() < 1e-6);
    }

    #[test]
    fn proc_stat_edge_cases_and_zero_delta() {
        assert_eq!(parse_proc_stat_cpu("cpu0 10 0 10 80\n"), None);
        assert_eq!(parse_proc_stat_cpu("cpu  10 0 10 80\n"), Some((100, 80)));
        assert_eq!(compute_cpu_usage_pct((100, 80), (100, 80)), None);
        assert_eq!(compute_cpu_usage_pct((100, 80), (90, 70)), None);
        assert!((compute_cpu_usage_pct((100, 80), (200, 80)).unwrap() - 100.0).abs() < 1e-6);
        assert!(compute_cpu_usage_pct((100, 80), (200, 180)).unwrap().abs() < 1e-6);
    }

    #[test]
    fn metrics_snapshot_clamps_values_and_caps_history() {
        let mut snap = MetricsSnapshot::default();
        assert_eq!(snap.latest_cpu(), None);
        assert_eq!(snap.latest_gpu(), None);

        snap.push_cpu(-10.0);
        assert_eq!(snap.latest_cpu(), Some(0.0));
        snap.push_gpu(150.0);
        assert_eq!(snap.latest_gpu(), Some(100.0));

        for i in 0..(MAX_HISTORY + 25) {
            snap.push_cpu((i % 100) as f64);
        }
        assert_eq!(snap.cpu_history.len(), MAX_HISTORY);
        assert_eq!(snap.latest_cpu(), Some(((MAX_HISTORY + 24) % 100) as f64));
    }

    #[test]
    fn parses_amd_pp_dpm_sclk_active_and_max_clock() {
        let sclk = "0: 300Mhz \n1: 1200Mhz *\n2: 2400Mhz \n";
        assert_eq!(parse_amd_pp_dpm_sclk(sclk), (Some(1200), Some(2400)));
        assert_eq!(parse_amd_pp_dpm_sclk("0: 500MHz *\n"), (Some(500), Some(500)));
        assert_eq!(parse_amd_pp_dpm_sclk(""), (None, None));
    }
}
