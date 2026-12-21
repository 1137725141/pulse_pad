pub use super::super::network::Network;
use super::super::network::Rate;
use std::{ffi::CStr, ptr, time::Instant};

pub fn sample(net: &mut Network, now: Instant) -> Vec<Rate> {
    let mut head = ptr::null_mut();
    if unsafe { libc::getifaddrs(&mut head) } != 0 {
        return Vec::new();
    }
    // Pass each borrowed name directly to the rate accumulator. No second
    // per-tick interface table is needed to extend Darwin's 32-bit counters.
    let rates = net.sample(now, true, |add| {
        let mut p = head;
        while !p.is_null() {
            let item = unsafe { &*p };
            p = item.ifa_next;
            if item.ifa_addr.is_null()
                || item.ifa_data.is_null()
                || item.ifa_name.is_null()
                || unsafe { (*item.ifa_addr).sa_family as i32 } != libc::AF_LINK
            {
                continue;
            }
            let Ok(name) = unsafe { CStr::from_ptr(item.ifa_name) }.to_str() else {
                continue;
            };
            let data = unsafe { &*item.ifa_data.cast::<libc::if_data>() };
            add(name, u64::from(data.ifi_ibytes), u64::from(data.ifi_obytes));
        }
    });
    unsafe { libc::freeifaddrs(head) };
    rates
}
