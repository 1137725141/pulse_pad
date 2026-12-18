use super::super::network::{Network as Rates, Rate};
use std::{collections::BTreeMap, ffi::CStr, ptr, time::Instant};

#[derive(Default)]
pub struct Network {
    rates: Rates,
    totals: BTreeMap<String, (u64, u64)>,
}

pub fn sample(net: &mut Network, now: Instant) -> Vec<Rate> {
    let mut head = ptr::null_mut();
    if unsafe { libc::getifaddrs(&mut head) } != 0 {
        return Vec::new();
    }
    let mut current = BTreeMap::new();
    let mut p = head;
    while !p.is_null() {
        // All pointers belong to the getifaddrs list until freeifaddrs below.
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
        let (rx, tx) = (data.ifi_ibytes, data.ifi_obytes);
        // Darwin's AF_LINK byte counters are 32-bit. Extend across wraps while
        // this interface is present, reset its baseline after disconnection.
        let sum = net
            .totals
            .get(name)
            .map_or((rx as u64, tx as u64), |&(r, t)| {
                // Treat a small backwards step as an interface reset, not a
                // multi-gigabyte transfer. The same rule is used on restart.
                let next = |old: u64, new: u32| {
                    let before = old as u32;
                    if before > new && before - new <= i32::MAX as u32 {
                        new as u64
                    } else {
                        old.saturating_add(new.wrapping_sub(before) as u64)
                    }
                };
                (next(r, rx), next(t, tx))
            });
        current.insert(name.to_owned(), sum);
    }
    unsafe {
        libc::freeifaddrs(head);
    }
    net.totals = current;
    net.rates.update(
        net.totals.iter().map(|(n, &(r, t))| (n.as_str(), r, t)),
        now,
    )
}
