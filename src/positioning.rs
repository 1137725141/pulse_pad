use crate::{
    winit::{dpi::PhysicalPosition, window::Window},
    App, Session, WinitWindowAccessor,
};
use slint::{ComponentHandle, Timer, TimerMode};
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Power(Option<(Instant, bool)>);
impl Power {
    pub fn battery(&mut self, now: Instant) -> bool {
        if let Some((at, battery)) = self.0 {
            if now.duration_since(at).as_secs() < 60 {
                return battery;
            }
        }
        #[cfg(target_os = "linux")]
        let battery = std::fs::read_dir("/sys/class/power_supply")
            .into_iter()
            .flatten()
            .flatten()
            .any(|e| {
                std::fs::read_to_string(e.path().join("status"))
                    .is_ok_and(|s| s.trim() == "Discharging")
            });
        #[cfg(target_os = "macos")]
        let battery = on_battery();
        self.0 = Some((now, battery));
        battery
    }
}
#[cfg(target_os = "macos")]
fn on_battery() -> bool {
    type Object = *const std::ffi::c_void;
    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        fn IOPSCopyPowerSourcesInfo() -> Object;
        fn IOPSGetProvidingPowerSourceType(info: Object) -> Object;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(info: Object);
        fn CFStringGetCString(s: Object, bytes: *mut i8, len: isize, encoding: u32) -> u8;
    }
    unsafe {
        let info = IOPSCopyPowerSourcesInfo();
        if info.is_null() {
            return false;
        }
        let source = IOPSGetProvidingPowerSourceType(info);
        let mut buf = [0i8; 64];
        let result = !source.is_null()
            && CFStringGetCString(source, buf.as_mut_ptr(), 64, 0x08000100) != 0
            && std::ffi::CStr::from_ptr(buf.as_ptr()).to_bytes() == b"Battery Power";
        CFRelease(info);
        result
    }
}
#[derive(Default)]
pub struct Position {
    settle: Timer,
    hide: Timer,
    tucked: Cell<Option<[i32; 2]>>,
    inside: Cell<bool>,
}
impl Position {
    pub fn is_tucked(&self) -> bool {
        self.tucked.get().is_some()
    }
}
fn layout(w: &Window) -> String {
    let mut screens: Vec<_> = w
        .available_monitors()
        .map(|m| {
            let p = m.position();
            let s = m.size();
            format!("{}_{}_{}_{}", p.x, p.y, s.width, s.height)
        })
        .collect();
    screens.sort();
    screens.join("-")
}
fn snap(pos: i32, start: i32, end: i32, d: i32) -> i32 {
    if pos.abs_diff(start) <= d as u32 {
        start
    } else if pos.abs_diff(end) <= d as u32 {
        end
    } else {
        pos
    }
}
impl Session {
    pub fn saved_position(&self, ui: &App) -> Option<[i32; 2]> {
        self.position.tucked.set(None);
        let cfg = self.cfg.borrow();
        ui.window()
            .with_winit_window(|w| cfg.displays.get(&layout(w)).copied())
            .flatten()
            .or(cfg.window_position)
    }
    pub fn remember(self: &Rc<Self>, pos: [i32; 2]) {
        if self.position.tucked.get().is_some() {
            return;
        }
        let weak = Rc::downgrade(self);
        self.position.settle.start(
            TimerMode::SingleShot,
            Duration::from_millis(200),
            move || {
                let Some(s) = weak.upgrade() else { return };
                let Some(ui) = s.ui.upgrade() else { return };
                if s.position.tucked.get().is_some() || !ui.window().is_visible() {
                    return;
                }
                ui.window().with_winit_window(|w| {
                    let Some(m) = w.current_monitor() else { return };
                    let p = m.position();
                    let z = m.size();
                    let size = w.outer_size();
                    let d = (12. * w.scale_factor()) as i32;
                    let mut target = pos;
                    if s.cfg.borrow().snap {
                        target = [
                            snap(pos[0], p.x, p.x + z.width as i32 - size.width as i32, d),
                            snap(pos[1], p.y, p.y + z.height as i32 - size.height as i32, d),
                        ];
                    }
                    let key = layout(w);
                    let mut cfg = s.cfg.borrow_mut();
                    if cfg.displays.get(&key) != Some(&target)
                        || cfg.window_position != Some(target)
                    {
                        if cfg.displays.len() >= 12 && !cfg.displays.contains_key(&key) {
                            cfg.displays.pop_first();
                        }
                        cfg.displays.insert(key, target);
                        cfg.window_position = Some(target);
                        s.schedule_config_save();
                    }
                    drop(cfg);
                    if pos != target {
                        w.set_outer_position(PhysicalPosition::new(target[0], target[1]));
                    }
                });
            },
        );
    }
    pub fn edge_enter(&self) {
        self.position.inside.set(true);
        self.position.hide.stop();
        if let Some(p) = self.position.tucked.take() {
            if let Some(ui) = self.ui.upgrade() {
                ui.window()
                    .with_winit_window(|w| w.set_outer_position(PhysicalPosition::new(p[0], p[1])));
            }
        }
    }
    pub fn edge_leave(self: &Rc<Self>) {
        self.position.inside.set(false);
        if !self.cfg.borrow().edge_hide {
            return;
        }
        let weak = Rc::downgrade(self);
        self.position.hide.start(
            TimerMode::SingleShot,
            Duration::from_millis(750),
            move || {
                let Some(s) = weak.upgrade() else { return };
                let Some(ui) = s.ui.upgrade() else { return };
                if s.position.inside.get()
                    || !ui.window().is_visible()
                    || !s.cfg.borrow().edge_hide
                    || ui.get_settings()
                    || ui.get_pad()
                {
                    return;
                }
                ui.window().with_winit_window(|w| {
                    let Ok(p) = w.outer_position() else { return };
                    let width = w.outer_size().width as i32;
                    let strip = (5. * w.scale_factor()) as i32;
                    let Some(left) = w.available_monitors().map(|m| m.position().x).min() else {
                        return;
                    };
                    let Some(right) = w
                        .available_monitors()
                        .map(|m| m.position().x + m.size().width as i32)
                        .max()
                    else {
                        return;
                    };
                    let x = if p.x == left {
                        left - width + strip
                    } else if p.x + width == right {
                        right - strip
                    } else {
                        return;
                    };
                    s.position.tucked.set(Some([p.x, p.y]));
                    w.set_outer_position(PhysicalPosition::new(x, p.y));
                });
            },
        );
    }
    pub fn mini_jump(self: &Rc<Self>, ui: &App, x: f32) {
        if !ui.get_mini() || ui.get_task_clock().task > 0 {
            return;
        }
        let layout = ui.get_mini_layout();
        let width = if layout.timer { 214. } else { 320. };
        let mut parts = Vec::new();
        if layout.cpu {
            parts.push(("cpu", 5.));
        }
        if layout.memory {
            parts.push(("memory", 5.));
        }
        if layout.network {
            parts.push(("network", 8.));
        }
        let total: f32 = parts.iter().map(|p| p.1).sum();
        let mut limit = 0.;
        for (key, weight) in parts {
            limit += width * weight / total;
            if x >= limit {
                continue;
            }
            if self.cfg.borrow().hidden.iter().any(|k| k == key) {
                return;
            }
            self.desktop_action(ui, "mini");
            self.page(ui, false, false);
            self.toggle_drawer(ui, key);
            break;
        }
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn snap_works_at_negative_origins() {
        assert_eq!(super::snap(-199, -200, 300, 12), -200);
        assert_eq!(super::snap(287, -200, 300, 12), 287);
    }
}
