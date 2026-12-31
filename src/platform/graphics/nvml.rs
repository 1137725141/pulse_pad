//! Read-only NVIDIA Management Library calls, all on the GPU worker.
//! Only bind the stable C interfaces we use. No NVIDIA SDK or link-time
//! driver dependency is required. All supported desktop targets are 64-bit.
use super::{Adapter, Process, Sample};
use crate::i18n::tr;
use libloading::Library;
use std::{
    collections::BTreeMap,
    ffi::{c_char, c_void, CStr},
    ptr,
};

type Device = *mut c_void;
type Status = i32;
const SUCCESS: Status = 0;
const INSUFFICIENT_SIZE: Status = 7;
type Init = unsafe extern "C" fn() -> Status;
type Query<T> = unsafe extern "C" fn(Device, *mut T) -> Status;
type Sensor = unsafe extern "C" fn(Device, u32, *mut u32) -> Status;
type Processes = unsafe extern "C" fn(Device, *mut u32, *mut ProcessInfo) -> Status;
type ProcessName = unsafe extern "C" fn(u32, *mut c_char, u32) -> Status;
type Fields = unsafe extern "C" fn(Device, i32, *mut FieldValue) -> Status;

// Pass only known driver statuses to the UI. Loader errors can include local paths.
#[derive(Clone, Copy, Debug)]
pub(super) struct Failure(Status);

impl Failure {
    pub(super) fn message(self) -> &'static str {
        match self.0 {
            4 => tr("gpu.permission"),
            9 => tr("gpu.not_loaded"),
            12 | 13 => tr("gpu.nvml"),
            18 => tr("gpu.version"),
            _ => tr("gpu.driver_error"),
        }
    }

    fn check(status: Status) -> Result<(), Self> {
        if status == SUCCESS {
            Ok(())
        } else {
            Err(Self(status))
        }
    }
}

impl From<libloading::Error> for Failure {
    fn from(_: libloading::Error) -> Self {
        Self(12)
    }
}

#[repr(C)]
#[derive(Default)]
struct Utilization {
    gpu: u32,
    memory: u32,
}

#[repr(C)]
#[derive(Default)]
struct Memory {
    total: u64,
    free: u64,
    used: u64,
}

#[repr(C)]
#[derive(Default)]
struct MemoryV2 {
    version: u32,
    total: u64,
    reserved: u64,
    free: u64,
    used: u64,
}

// nvmlProcessInfo_t for both _v2 and _v3. Do not call the unversioned
// export with this layout: it has a different array stride.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ProcessInfo {
    pid: u32,
    bytes: u64,
    gpu_instance: u32,
    compute_instance: u32,
}

#[repr(C)]
#[derive(Default)]
struct FieldValue {
    id: u32,
    scope: u32,
    timestamp: i64,
    latency: i64,
    kind: u32,
    status: Status,
    value: u64, // 8-byte nvmlValue_t union, decoded only after checking kind.
}

pub(super) struct Driver {
    library: Library,
    shutdown: Init,
}

impl Drop for Driver {
    fn drop(&mut self) {
        // Exactly one successful init per Driver. The library is still loaded.
        unsafe { (self.shutdown)() };
    }
}

impl Driver {
    pub(super) fn open() -> Result<Self, Failure> {
        // SAFETY: resolve the installed driver by its platform soname. On
        // Windows never search the application's directory or working directory.
        unsafe {
            #[cfg(target_os = "linux")]
            let library = Library::new("libnvidia-ml.so.1")?;
            #[cfg(windows)]
            let library = {
                use libloading::os::windows::{Library as Dll, LOAD_LIBRARY_SEARCH_SYSTEM32};
                Library::from(Dll::load_with_flags(
                    "nvml.dll",
                    LOAD_LIBRARY_SEARCH_SYSTEM32,
                )?)
            };
            let shutdown = *library.get::<Init>(b"nvmlShutdown\0")?;
            let init = library.get::<Init>(b"nvmlInit_v2\0")?;
            Failure::check(init())?;
            Ok(Self { library, shutdown })
        }
    }

    #[cfg(target_os = "linux")]
    fn device(&self, adapter: &Adapter) -> Result<Device, Failure> {
        type ByPci = unsafe extern "C" fn(*const c_char, *mut Device) -> Status;
        let slot = std::ffi::CString::new(adapter.pci.as_str()).map_err(|_| Failure(2))?;
        let mut device = ptr::null_mut();
        // The driver accepts the kernel's domain:bus:slot.function form.
        unsafe {
            let lookup = self
                .library
                .get::<ByPci>(b"nvmlDeviceGetHandleByPciBusId_v2\0")?;
            Failure::check(lookup(slot.as_ptr(), &mut device))?;
            (!device.is_null()).then_some(device).ok_or(Failure(6))
        }
    }

    #[cfg(windows)]
    fn device(&self, adapter: &Adapter) -> Result<Device, Failure> {
        type Count = unsafe extern "C" fn(*mut u32) -> Status;
        type ByIndex = unsafe extern "C" fn(u32, *mut Device) -> Status;
        type Name = unsafe extern "C" fn(Device, *mut c_char, u32) -> Status;
        // DXCore includes non-NVIDIA devices and orders them independently.
        // Match the model and its occurrence, never the DXCore list index.
        unsafe {
            let count = self.library.get::<Count>(b"nvmlDeviceGetCount_v2\0")?;
            let lookup = self
                .library
                .get::<ByIndex>(b"nvmlDeviceGetHandleByIndex_v2\0")?;
            let name = self.library.get::<Name>(b"nvmlDeviceGetName\0")?;
            let mut n = 0;
            Failure::check(count(&mut n))?;
            let mut occurrence = 0;
            for i in 0..n.min(128) {
                let mut device = ptr::null_mut();
                let mut buffer = [0u8; 128];
                if lookup(i, &mut device) != SUCCESS
                    || device.is_null()
                    || name(device, buffer.as_mut_ptr().cast(), buffer.len() as u32) != SUCCESS
                {
                    continue;
                }
                let Ok(model) = CStr::from_bytes_until_nul(&buffer) else {
                    continue;
                };
                if model
                    .to_bytes()
                    .eq_ignore_ascii_case(adapter.name.as_bytes())
                {
                    if occurrence == adapter.occurrence {
                        return Ok(device);
                    }
                    occurrence += 1;
                }
            }
        }
        Err(Failure(6))
    }

    pub(super) fn read(
        &self,
        adapter: &Adapter,
        expanded: bool,
        current: &impl Fn() -> bool,
    ) -> Result<Sample, Failure> {
        if !current() {
            return Ok(Sample::default());
        }
        let device = self.device(adapter)?;
        if !current() {
            return Ok(Sample::default());
        }
        let mut used = Utilization::default();
        let mut result = Sample::default();
        // Every output below is a live, writable repr(C) buffer of the
        // matching ABI type. Never interpret a failed call as a zero sample.
        unsafe {
            if self
                .library
                .get::<Query<Utilization>>(b"nvmlDeviceGetUtilizationRates\0")
                .is_ok_and(|f| f(device, &mut used) == SUCCESS)
                && used.gpu <= 100
            {
                result.usage = Some(used.gpu);
            }
            result.memory = self.memory(device);
            let sensor = |name: &[u8]| {
                let f = self.library.get::<Sensor>(name).ok()?;
                let mut value = 0;
                // NVML_TEMPERATURE_GPU and NVML_CLOCK_GRAPHICS are both 0.
                (f(device, 0, &mut value) == SUCCESS && value != u32::MAX).then_some(value)
            };
            result.temperature = sensor(b"nvmlDeviceGetTemperature\0").filter(|&v| v < 256);
            result.clock = sensor(b"nvmlDeviceGetClockInfo\0");
            result.power = self.instant_power(device).or_else(|| {
                let get = self
                    .library
                    .get::<Query<u32>>(b"nvmlDeviceGetPowerUsage\0")
                    .ok()?;
                let mut mw = 0;
                (get(device, &mut mw) == SUCCESS && mw != u32::MAX).then_some(mw)
            });
        }
        if expanded && current() {
            self.read_processes(device, &mut result, current);
        }
        Ok(result)
    }

    fn memory(&self, device: Device) -> Option<(u64, u64)> {
        // v2 separates driver reservations from allocated memory. Older
        // releases expose only the aggregate used count via the original ABI.
        let mut v2 = MemoryV2 {
            version: (2 << 24) | std::mem::size_of::<MemoryV2>() as u32,
            ..Default::default()
        };
        let (used, total) = unsafe {
            if self
                .library
                .get::<Query<MemoryV2>>(b"nvmlDeviceGetMemoryInfo_v2\0")
                .is_ok_and(|f| f(device, &mut v2) == SUCCESS)
            {
                (v2.used, v2.total)
            } else {
                let mut v1 = Memory::default();
                let get = self
                    .library
                    .get::<Query<Memory>>(b"nvmlDeviceGetMemoryInfo\0")
                    .ok()?;
                if get(device, &mut v1) != SUCCESS {
                    return None;
                }
                (v1.used, v1.total)
            }
        };
        (total > 0 && total != u64::MAX && used <= total).then_some((used, total))
    }

    fn instant_power(&self, device: Device) -> Option<u32> {
        // Recent GPUs can return a one-second mean from GetPowerUsage.
        // Prefer NVML_FI_DEV_POWER_INSTANT, in mW, at GPU scope.
        let mut field = FieldValue {
            id: 186,
            status: -1,
            ..Default::default()
        };
        unsafe {
            let read = self
                .library
                .get::<Fields>(b"nvmlDeviceGetFieldValues\0")
                .ok()?;
            if read(device, 1, &mut field) != SUCCESS || field.status != SUCCESS {
                return None;
            }
        }
        let mw = match field.kind {
            1 => field.value as u32,
            2 | 3 => field.value.try_into().ok()?,
            _ => return None,
        };
        (mw != u32::MAX).then_some(mw)
    }

    fn read_processes(&self, device: Device, sample: &mut Sample, current: &impl Fn() -> bool) {
        let mut pids = BTreeMap::new();
        let mut successful = 0;
        for (v3, v2) in [
            (
                c"nvmlDeviceGetGraphicsRunningProcesses_v3",
                c"nvmlDeviceGetGraphicsRunningProcesses_v2",
            ),
            (
                c"nvmlDeviceGetComputeRunningProcesses_v3",
                c"nvmlDeviceGetComputeRunningProcesses_v2",
            ),
        ] {
            if !current() {
                return;
            }
            // Both versions report the full per-PID allocation, even if the
            // process owns both graphics and compute contexts.
            let query = unsafe {
                self.library
                    .get::<Processes>(v3.to_bytes_with_nul())
                    .or_else(|_| self.library.get::<Processes>(v2.to_bytes_with_nul()))
            };
            if let Ok(query) = query {
                if let Some(rows) = process_list(|count, buf| unsafe { query(device, count, buf) })
                {
                    successful += 1;
                    merge(&mut pids, rows);
                }
            }
        }
        if successful == 0 {
            return;
        }
        let mut rows: Vec<_> = pids.into_iter().collect();
        rows.sort_unstable_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let mut processes = Vec::new();
        sample.partial = successful < 2 || rows.len() > 128;
        for (pid, bytes) in rows.into_iter().take(128) {
            if !current() {
                return;
            }
            let name = self.process_name(pid).unwrap_or_default();
            processes.push(Process { pid, name, bytes });
        }
        sample.processes = Some(processes);
    }

    fn process_name(&self, pid: u32) -> Option<String> {
        let mut buffer = [0_u8; 1024];
        unsafe {
            let get = self
                .library
                .get::<ProcessName>(b"nvmlSystemGetProcessName\0")
                .ok()?;
            if get(pid, buffer.as_mut_ptr().cast(), buffer.len() as u32) != SUCCESS {
                return None;
            }
        }
        let text = CStr::from_bytes_until_nul(&buffer).ok()?.to_string_lossy();
        Some(basename(&text))
    }
}

fn basename(text: &str) -> String {
    text.rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .trim()
        .trim_end_matches(" (deleted)")
        .replace(char::is_control, " ")
        .chars()
        .take(96)
        .collect()
}

fn process_list(
    mut query: impl FnMut(&mut u32, *mut ProcessInfo) -> Status,
) -> Option<Vec<ProcessInfo>> {
    let mut rows = vec![ProcessInfo::default(); 16];
    for _ in 0..3 {
        let mut count = rows.len() as u32;
        let status = query(&mut count, rows.as_mut_ptr());
        let count = count as usize;
        match status {
            SUCCESS if count <= rows.len() => {
                rows.truncate(count);
                return Some(rows);
            }
            INSUFFICIENT_SIZE if count > rows.len() && count <= 4096 => {
                rows.resize((count + 8).min(4096), ProcessInfo::default());
            }
            _ => return None,
        }
    }
    None
}

fn merge(pids: &mut BTreeMap<u32, Option<u64>>, rows: Vec<ProcessInfo>) {
    for row in rows {
        if row.pid == 0 {
            continue;
        }
        // WDDM reports NVML_VALUE_NOT_AVAILABLE instead of a byte count.
        let bytes = (row.bytes != u64::MAX).then_some(row.bytes);
        let previous = pids.entry(row.pid).or_default();
        *previous = (*previous).max(bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initialization_failures_keep_their_reason_during_the_retry_delay() {
        use super::super::Source;
        use std::time::{Duration, Instant};

        let adapter = Adapter {
            name: "NVIDIA Test".into(),
            #[cfg(target_os = "linux")]
            pci: "test".into(),
            #[cfg(windows)]
            occurrence: 0,
        };
        assert!(Failure::check(SUCCESS).is_ok());
        for (status, reason) in [
            (4, "Permission"),
            (9, "not loaded"),
            (12, "NVML"),
            (18, "versions"),
        ] {
            let issue = Failure::check(status).unwrap_err().message();
            assert!(issue.contains(reason));
            let mut source = Source {
                driver: None,
                retry: Some((Instant::now() + Duration::from_secs(10), issue)),
            };
            for expanded in [false, true] {
                let sample = source.read(Some(&adapter), expanded, &|| true);
                let ui = sample.reading();
                assert_eq!(ui.issue, issue);
                assert!(!ui.live && sample.processes.is_none());
                assert_eq!(ui.usage, -1);
            }
            assert!(source.read(None, false, &|| true).issue.is_empty());
            assert!(source.retry.is_none());
        }
    }

    #[test]
    fn driver_layouts_and_processes_match_the_64_bit_abi() {
        use std::mem::{offset_of, size_of};
        assert_eq!(size_of::<Utilization>(), 8);
        assert_eq!(size_of::<Memory>(), 24);
        assert_eq!(size_of::<MemoryV2>(), 40);
        assert_eq!(offset_of!(MemoryV2, used), 32);
        assert_eq!(size_of::<ProcessInfo>(), 24);
        assert_eq!(offset_of!(ProcessInfo, bytes), 8);
        assert_eq!(size_of::<FieldValue>(), 40);
        assert_eq!(offset_of!(FieldValue, value), 32);
        let info = |pid, bytes| ProcessInfo {
            pid,
            bytes,
            ..Default::default()
        };
        let mut entries = BTreeMap::new();
        merge(
            &mut entries,
            vec![info(10, 200), info(20, 0), info(30, u64::MAX)],
        );
        merge(
            &mut entries,
            vec![info(10, 196), info(20, u64::MAX), info(0, 47)],
        );
        assert_eq!(
            entries,
            BTreeMap::from([(10, Some(200)), (20, Some(0)), (30, None)])
        );
    }

    #[test]
    fn process_races_are_bounded_and_failures_are_distinct_from_idle() {
        let mut calls = 0;
        let rows = process_list(|count, out| {
            calls += 1;
            if calls == 1 {
                *count = 20;
                return INSUFFICIENT_SIZE;
            }
            assert!(*count >= 20);
            *count = 1;
            unsafe {
                (*out).pid = 42;
            }
            SUCCESS
        })
        .unwrap();
        assert_eq!(calls, 2);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].pid, 42);
        assert!(process_list(|n, _| {
            *n = 0;
            SUCCESS
        })
        .unwrap()
        .is_empty());
        assert!(process_list(|_, _| 3).is_none());
        assert!(process_list(|n, _| {
            *n = u32::MAX;
            INSUFFICIENT_SIZE
        })
        .is_none());
        assert!(process_list(|n, _| {
            *n += 1;
            SUCCESS
        })
        .is_none());
        assert!(process_list(|n, _| {
            *n += 1;
            INSUFFICIENT_SIZE
        })
        .is_none());
    }

    #[test]
    fn names_exclude_private_paths_and_controls() {
        assert_eq!(basename("/bin/python (deleted)"), "python");
        assert_eq!(basename(r"Apps\Browser\chrome.exe"), "chrome.exe");
        assert_eq!(basename("render\nprocess"), "render process");
    }
}
