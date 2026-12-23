//! Desktop and agent share the same unprivileged Windows counters.
mod process;
pub use super::network::Network;
use super::{
    memory::{Memory, Pressure},
    network::Rate,
};
pub use process::{birth, Processes};
use std::{
    mem::size_of,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    ptr,
    time::Instant,
};
use windows_sys::{
    Wdk::System::SystemInformation::{
        NtQuerySystemInformation, SystemProcessorPerformanceInformation,
    },
    Win32::{
        Foundation::CloseHandle,
        NetworkManagement::{IpHelper::*, Ndis::IfOperStatusUp},
        Networking::WinSock::{AF_INET, AF_INET6, AF_UNSPEC},
        System::{
            Memory::*, ProcessStatus::*, SystemInformation::*,
            WindowsProgramming::SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION as Core,
        },
    },
};

#[derive(Default)]
pub struct Cpu {
    old: Vec<Core>,
    current: Vec<Core>,
}
impl Cpu {
    pub fn reset(&mut self) {
        self.old.clear();
    }
    pub fn sample(&mut self) -> (Option<f64>, Option<f64>, Option<f64>) {
        if self.current.is_empty() {
            self.current.resize(64, Core::default());
        }
        let mut bytes = 0;
        for _ in 0..2 {
            let size = std::mem::size_of_val(self.current.as_slice());
            let rc = unsafe {
                NtQuerySystemInformation(
                    SystemProcessorPerformanceInformation,
                    self.current.as_mut_ptr().cast(),
                    size as u32,
                    &mut bytes,
                )
            };
            if rc < 0 {
                if (size + 1..=size_of::<Core>() * 4096).contains(&(bytes as usize)) {
                    self.current
                        .resize(bytes as usize / size_of::<Core>(), Core::default());
                    continue;
                }
                break;
            }
            let Some(cores) = self.current.get(..bytes as usize / size_of::<Core>()) else {
                break;
            };
            let mut busy = 0.;
            let mut total = 0.;
            let mut peak = 0f64;
            if cores.len() == self.old.len() {
                for (a, b) in self.old.iter().zip(cores) {
                    // Windows includes idle time in kernel time.
                    let t = (b.KernelTime - a.KernelTime) + (b.UserTime - a.UserTime);
                    if t <= 0 {
                        continue;
                    }
                    let active = (t - (b.IdleTime - a.IdleTime)).clamp(0, t) as f64;
                    busy += active;
                    total += t as f64;
                    peak = peak.max(100. * active / t as f64);
                }
            }
            self.old.clear();
            self.old.extend_from_slice(cores);
            if total > 0. {
                return (Some(100. * busy / total), Some(peak), None);
            }
            break;
        }
        (None, None, None)
    }
}

pub fn memory() -> Option<Memory> {
    let mut m = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    if unsafe { GlobalMemoryStatusEx(&mut m) } == 0 || m.ullTotalPhys == 0 {
        return None;
    }
    unsafe extern "system" fn page(
        ctx: *mut std::ffi::c_void,
        info: *mut ENUM_PAGE_FILE_INFORMATION,
        _name: *const u16,
    ) -> i32 {
        let sums = &mut *ctx.cast::<[u64; 2]>();
        sums[0] += (*info).TotalInUse as u64;
        sums[1] += (*info).TotalSize as u64;
        1
    }
    let mut sums = [0u64; 2];
    let mut sys = SYSTEM_INFO::default();
    unsafe {
        GetSystemInfo(&mut sys);
    }
    let size = sys.dwPageSize as u64;
    // Commit limits include RAM. Enumerate page files for actual usage.
    let ok = unsafe { K32EnumPageFilesW(Some(page), ptr::from_mut(&mut sums).cast()) } != 0;
    let mut low = 0;
    let pressure = unsafe {
        let signal = CreateMemoryResourceNotification(LowMemoryResourceNotification);
        if signal.is_null() {
            Pressure::Unknown
        } else {
            let valid = QueryMemoryResourceNotification(signal, &mut low) != 0;
            CloseHandle(signal);
            match (valid, low) {
                (false, _) => Pressure::Unknown,
                (true, 0) => Pressure::Normal,
                _ => Pressure::Critical,
            }
        }
    };
    Some(Memory {
        total: m.ullTotalPhys,
        used: m.ullTotalPhys.saturating_sub(m.ullAvailPhys),
        swap_used: if ok { sums[0] * size } else { 0 },
        swap_total: ok.then_some(sums[1] * size),
        psi: None,
        pressure,
    })
}

fn label(raw: &[u16]) -> String {
    String::from_utf16_lossy(raw.split(|c| *c == 0).next().unwrap_or_default())
}
struct Table<T>(*mut T);
impl<T> Drop for Table<T> {
    fn drop(&mut self) {
        unsafe { FreeMibTable(self.0.cast()) }
    }
}
pub fn network(state: &mut Network, now: Instant) -> Vec<Rate> {
    state.sample(now, false, |emit| unsafe {
        let mut p = ptr::null_mut();
        if GetIfTable2(&mut p) != 0 {
            return;
        }
        let _guard = Table(p);
        // Both IP Helper tables end in a variable-length array of NumEntries rows.
        for i in 0..(*p).NumEntries as usize {
            let row = &*ptr::addr_of!((*p).Table).cast::<MIB_IF_ROW2>().add(i);
            if row.OperStatus != IfOperStatusUp || row.Type == IF_TYPE_SOFTWARE_LOOPBACK {
                continue;
            }
            let name = label(&row.Alias);
            if !name.is_empty() {
                emit(&name, row.InOctets, row.OutOctets);
            }
        }
    })
}

pub(crate) fn for_each_address(mut visit: impl FnMut(&str, IpAddr)) -> bool {
    unsafe {
        let mut p = ptr::null_mut();
        if GetUnicastIpAddressTable(AF_UNSPEC, &mut p) != 0 {
            return false;
        }
        let _guard = Table(p);
        for i in 0..(*p).NumEntries as usize {
            let row = &*ptr::addr_of!((*p).Table)
                .cast::<MIB_UNICASTIPADDRESS_ROW>()
                .add(i);
            let mut alias = [0; 257];
            if row.ValidLifetime == 0
                || ConvertInterfaceLuidToAlias(&row.InterfaceLuid, alias.as_mut_ptr(), alias.len())
                    != 0
            {
                continue;
            }
            let addr = match row.Address.si_family {
                AF_INET => IpAddr::V4(Ipv4Addr::from(
                    row.Address.Ipv4.sin_addr.S_un.S_addr.to_ne_bytes(),
                )),
                AF_INET6 => IpAddr::V6(Ipv6Addr::from(row.Address.Ipv6.sin6_addr.u.Byte)),
                _ => continue,
            };
            visit(&label(&alias).to_ascii_lowercase(), addr);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn live_windows_native_counters() {
        let mut cpu = Cpu::default();
        assert!(cpu.sample().0.is_none());
        std::thread::sleep(std::time::Duration::from_millis(300));
        let (load, peak, _) = cpu.sample();
        assert!((0.0..=100.).contains(&load.unwrap()) && peak.unwrap() >= load.unwrap() - 0.01);
        cpu.reset();
        assert!(cpu.sample().0.is_none());
        let m = memory().unwrap();
        assert!(m.used > 0 && m.used <= m.total);
        assert!(super::super::storage::capacity().unwrap().available > 0.);
        assert!(for_each_address(|_, _| {}));
        assert!(!network(&mut Network::default(), Instant::now()).is_empty());
        let mut processes = Processes::default();
        let rows = processes.sample(false, false, || false).unwrap();
        assert!(!rows.is_empty() && rows.len() <= 10);
        assert_eq!(rows.len(), processes.identities.len());
        assert!(processes.sample(true, true, || true).is_none());
    }
}

pub fn boot_time() -> Option<u64> {
    Some(crate::memo::now().checked_sub(unsafe { GetTickCount64() })? / 1000)
}
