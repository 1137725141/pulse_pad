mod network;
mod process;
pub(crate) use super::darwin::excluded_mounts as mountpoints;
use super::{darwin, memory::Memory};
pub use network::{sample as network, Network};
pub(super) use process::executable;
#[cfg(test)]
pub(crate) use process::usage;
pub use process::Processes;
use std::{
    ffi::CStr,
    mem::{size_of, MaybeUninit},
    ptr,
    sync::OnceLock,
};

// mach_host_self returns a send right. Hold one for the process lifetime.
#[allow(deprecated)] // Use the system ABI already bound by libc.
fn host() -> libc::host_t {
    static HOST: OnceLock<libc::host_t> = OnceLock::new();
    *HOST.get_or_init(|| unsafe { libc::mach_host_self() })
}

#[derive(Default)]
pub struct Cpu(Vec<[u32; 4]>);
impl Cpu {
    pub fn reset(&mut self) {
        self.0.clear();
    }

    pub fn sample(&mut self) -> (Option<f64>, Option<f64>, Option<f64>) {
        let (mut cpus, mut count, mut raw) = (0, 0, ptr::null_mut());
        let rc = unsafe {
            libc::host_processor_info(
                host(),
                libc::PROCESSOR_CPU_LOAD_INFO,
                &mut cpus,
                &mut raw,
                &mut count,
            )
        };
        if rc != 0 || raw.is_null() {
            return (None, None, None);
        }
        let mut load = (None, None);
        if cpus.checked_mul(4) == Some(count) {
            // Mach returns count integer_t words in an out-of-line allocation.
            let current =
                unsafe { std::slice::from_raw_parts(raw.cast::<[u32; 4]>(), cpus as usize) };
            load = darwin::cpu_load(&self.0, current);
            self.0.clear();
            self.0.extend_from_slice(current);
        }
        #[allow(deprecated)]
        unsafe {
            libc::vm_deallocate(
                libc::mach_task_self(),
                raw as usize,
                count as usize * size_of::<i32>(),
            );
        }
        (load.0, load.1, None)
    }
}

// Caller supplies the documented output type for the fixed sysctl name.
unsafe fn sysctl<T>(name: &CStr) -> Option<T> {
    let mut out = MaybeUninit::<T>::uninit();
    let mut len = size_of::<T>();
    let rc = libc::sysctlbyname(
        name.as_ptr(),
        out.as_mut_ptr().cast(),
        &mut len,
        ptr::null_mut(),
        0,
    );
    (rc == 0 && len == size_of::<T>()).then(|| out.assume_init())
}

pub fn memory() -> Option<Memory> {
    static GEOMETRY: OnceLock<(u64, libc::c_long)> = OnceLock::new();
    let (total, page) = match GEOMETRY.get() {
        Some(&pair) => pair,
        None => unsafe {
            let pair = (
                sysctl::<u64>(c"hw.memsize")?,
                libc::sysconf(libc::_SC_PAGESIZE),
            );
            if pair.0 > 0 && pair.1 > 0 {
                let _ = GEOMETRY.set(pair);
            }
            pair
        },
    };
    if total == 0 || page <= 0 {
        return None;
    }
    let mut vm = MaybeUninit::<libc::vm_statistics64>::zeroed();
    let mut words = libc::HOST_VM_INFO64_COUNT;
    if unsafe {
        libc::host_statistics64(
            host(),
            libc::HOST_VM_INFO64,
            vm.as_mut_ptr().cast(),
            &mut words,
        )
    } != 0
        || words != libc::HOST_VM_INFO64_COUNT
    {
        return None;
    }
    let v = unsafe { vm.assume_init() };
    let pages = u64::from(v.internal_page_count.saturating_sub(v.purgeable_count))
        + u64::from(v.wire_count)
        + u64::from(v.compressor_page_count);
    let swap = unsafe { sysctl::<libc::xsw_usage>(c"vm.swapusage") };
    let level = unsafe { sysctl::<u32>(c"kern.memorystatus_vm_pressure_level") };
    Some(Memory {
        total,
        used: (pages * page as u64).min(total),
        swap_used: swap.as_ref().map_or(0, |s| s.xsu_used),
        swap_total: swap.map(|s| s.xsu_total),
        psi: None,
        pressure: super::memory::Pressure::darwin(level),
    })
}

pub fn boot_time() -> Option<u64> {
    let time = unsafe { sysctl::<libc::timeval>(c"kern.boottime") }?;
    u64::try_from(time.tv_sec).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn watched_process_uses_the_same_mach_identity_and_physical_footprint() {
        let pid = std::process::id() as i32;
        let born = usage(pid).unwrap().ri_proc_start_abstime;
        let mut processes = Processes::default();
        processes
            .watch
            .prepare(vec![crate::collectors::watch::Target {
                name: "test".into(),
                process: Some(crate::desktop_state::ProcessIdentity { pid, born }),
            }]);
        processes.sample(false, true, || false).unwrap();
        let data = processes.watch.finish();
        assert_eq!(data[0].1.count, 1);
        assert!(data[0].1.bytes().unwrap() > 0);
        assert!(data[0].1.age.unwrap() <= crate::collectors::summary::uptime().unwrap());
    }

    #[test]
    fn native_counters_return_live_samples() {
        let mut cpu = Cpu::default();
        cpu.sample();
        std::thread::sleep(std::time::Duration::from_millis(120));
        let (avg, peak, temp) = cpu.sample();
        assert!((0.0..=100.).contains(&avg.unwrap()) && peak.is_some() && temp.is_none());
        assert!(memory().unwrap().total > 0);
        assert!(network(&mut Network::default(), std::time::Instant::now())
            .iter()
            .any(|i| i.name == "lo0"));
        assert!(Processes::default()
            .sample(false, true, || false)
            .is_some_and(|rows| !rows.is_empty() && rows.len() <= 10));
    }
}
