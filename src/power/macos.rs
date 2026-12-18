//! IOPowerSources exports normalized charge and Apple's time estimates. Registry
//! fields are optional, and raw capacities must never mix with normalized charge.
use super::{percentage, Battery};
use std::{
    ffi::{c_char, c_void, CStr},
    ptr,
};

type Object = *const c_void;
#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOPSCopyPowerSourcesInfo() -> Object;
    fn IOPSCopyPowerSourcesList(info: Object) -> Object;
    fn IOPSGetPowerSourceDescription(info: Object, item: Object) -> Object;
    fn IOServiceMatching(name: *const c_char) -> Object;
    fn IOServiceGetMatchingService(port: u32, matching: Object) -> u32;
    fn IORegistryEntryCreateCFProperty(
        entry: u32,
        key: Object,
        allocator: Object,
        options: u32,
    ) -> Object;
    fn IOObjectRelease(entry: u32) -> i32;
}
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(object: Object);
    fn CFStringCreateWithCString(alloc: Object, bytes: *const c_char, encoding: u32) -> Object;
    fn CFArrayGetCount(array: Object) -> isize;
    fn CFArrayGetValueAtIndex(array: Object, index: isize) -> Object;
    fn CFDictionaryGetValue(dict: Object, key: Object) -> Object;
    fn CFGetTypeID(obj: Object) -> usize;
    fn CFNumberGetTypeID() -> usize;
    fn CFNumberGetValue(n: Object, kind: isize, out: *mut c_void) -> u8;
    fn CFEqual(a: Object, b: Object) -> u8;
    static kCFBooleanTrue: Object;
}

// Only Copy/Create results enter this guard. The dictionary and its values
// are borrowed from info and must not be released separately.
struct Owned(Object);
impl Owned {
    fn new(object: Object) -> Option<Self> {
        (!object.is_null()).then(|| Self(object))
    }
    fn key(s: &CStr) -> Option<Self> {
        Self::new(unsafe { CFStringCreateWithCString(ptr::null(), s.as_ptr(), 0x08000100) })
    }
}
impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) }
    }
}
fn number(n: Object) -> Option<i64> {
    let mut v = 0i64;
    unsafe {
        (!n.is_null()
            && CFGetTypeID(n) == CFNumberGetTypeID()
            && CFNumberGetValue(n, 4, ptr::addr_of_mut!(v).cast()) != 0)
            .then_some(v)
    }
}
fn extras(battery: &mut Battery) {
    // IOServiceGetMatchingService consumes the matching dictionary.
    let service = unsafe {
        let spec = IOServiceMatching(c"AppleSmartBattery".as_ptr());
        if spec.is_null() {
            return;
        }
        IOServiceGetMatchingService(0, spec)
    };
    if service == 0 {
        return;
    }
    let field = |name: &CStr| {
        let key = Owned::key(name)?;
        let value =
            Owned::new(unsafe { IORegistryEntryCreateCFProperty(service, key.0, ptr::null(), 0) })?;
        number(value.0)
    };
    battery.cycles = field(c"CycleCount").and_then(|n| u32::try_from(n).ok());
    battery.health = field(c"AppleRawMaxCapacity")
        .zip(field(c"DesignCapacity"))
        .and_then(|(max, design)| percentage(max as f64, design as f64));
    if let (Some(mv), Some(ma)) = (
        field(c"Voltage"),
        field(c"InstantAmperage").or_else(|| field(c"Amperage")),
    ) {
        battery.watts = Some(mv as f64 * ma.unsigned_abs() as f64 / 1e6);
    }
    unsafe {
        IOObjectRelease(service);
    }
}
pub(super) fn read() -> Option<Battery> {
    unsafe {
        let info = Owned::new(IOPSCopyPowerSourcesInfo())?;
        let list = Owned::new(IOPSCopyPowerSourcesList(info.0))?;
        for i in 0..CFArrayGetCount(list.0) {
            let source = IOPSGetPowerSourceDescription(info.0, CFArrayGetValueAtIndex(list.0, i));
            if source.is_null() {
                continue;
            }
            let get = |name: &CStr| {
                let key = Owned::key(name)?;
                let value = CFDictionaryGetValue(source, key.0);
                (!value.is_null()).then_some(value)
            };
            let matches = |key: &CStr, text: &CStr| {
                get(key)
                    .zip(Owned::key(text))
                    .is_some_and(|(v, s)| CFEqual(v, s.0) != 0)
            };
            if !matches(c"Type", c"InternalBattery")
                || get(c"Is Present").is_some_and(|v| v != kCFBooleanTrue)
            {
                continue;
            }
            let charge = percentage(
                number(get(c"Current Capacity")?)? as f64,
                number(get(c"Max Capacity")?)? as f64,
            )?;
            let charging = get(c"Is Charging") == Some(kCFBooleanTrue);
            let discharging = matches(c"Power Source State", c"Battery Power");
            let minutes = get(if charging {
                c"Time to Full Charge"
            } else {
                c"Time to Empty"
            })
            .and_then(number)
            .and_then(|v| u32::try_from(v).ok());
            let mut battery = Battery {
                charge,
                charging,
                discharging,
                minutes,
                ..Battery::default()
            };
            extras(&mut battery);
            return Some(battery);
        }
    }
    None
}
