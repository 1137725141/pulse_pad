use crate::i18n::tr;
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
pub struct Position {
    settle: Timer,
    hide: Timer,
    slide: Timer,
    auto_position: Cell<Option<[i32; 2]>>,
    anchor: Cell<Option<[i32; 2]>>,
    pub input_changed: Cell<bool>,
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
        self.position.slide.stop();
        self.position.hide.stop();
        self.position.tucked.set(None);
        self.position.anchor.set(None);
        let cfg = self.cfg.borrow();
        ui.window()
            .with_winit_window(|w| cfg.displays.get(&layout(w)).copied())
            .flatten()
            .or(cfg.window_position)
    }
    pub fn restore_anchor(
        &self,
        saved: [i32; 2],
        applied: [i32; 2],
        screen: [i32; 2],
        dimensions: [u32; 2],
    ) {
        // Restore the pre-drawer anchor only on the same display. A detached
        // display must not pull a newly placed window back out of view.
        let inside =
            (0..2).all(|i| saved[i] >= screen[i] && saved[i].abs_diff(screen[i]) < dimensions[i]);
        self.position
            .anchor
            .set((inside && saved != applied).then_some(saved));
    }
    pub fn remember(self: &Rc<Self>, pos: [i32; 2]) {
        if self.position.is_tucked()
            || self.position.slide.running()
            || self.position.auto_position.get() == Some(pos)
        {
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
                    if s.position.auto_position.get() == Some(pos)
                        || s.position.slide.running()
                        || w.outer_position().is_ok_and(|p| [p.x, p.y] != pos)
                    {
                        return;
                    }
                    s.position.auto_position.set(None);
                    s.position.anchor.set(None);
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
    pub fn fit_frame(&self, ui: &App, size: slint::PhysicalSize) {
        if self.position.is_tucked() || self.position.slide.running() || !ui.window().is_visible() {
            return;
        }
        ui.window().with_winit_window(|w| {
            let (Some(m), Ok(p)) = (w.current_monitor(), w.outer_position()) else {
                return;
            };
            let (origin, screen) = (m.position(), m.size());
            let here = [p.x, p.y];
            // Some X11 window managers report the last drag only on the
            // next resize. Detect the new origin before the debounce fires.
            // A move on both axes cannot be a vertical drawer adjustment.
            let moved = self
                .position
                .auto_position
                .get()
                .is_some_and(|last| last[0] != here[0] && last[1] != here[1]);
            let anchor = self
                .position
                .anchor
                .get()
                .filter(|_| !moved)
                .unwrap_or(here);
            let target = crate::desktop_state::clamp_position(
                anchor,
                [origin.x, origin.y],
                [screen.width, screen.height],
                [size.width, size.height],
            );
            // A tall drawer can push the panel up. Preserve the user's drag
            // anchor, even through intermediate frames of the resize.
            // An intermediate off-screen frame from a just-finished edge
            // slide must never become the anchor for future resizes.
            self.restore_anchor(
                anchor,
                target,
                [origin.x, origin.y],
                [screen.width, screen.height],
            );
            if [p.x, p.y] != target {
                self.move_transient(w, target);
            }
        });
    }
    pub fn move_transient(&self, w: &Window, pos: [i32; 2]) {
        self.position.auto_position.set(Some(pos));
        w.set_outer_position(PhysicalPosition::new(pos[0], pos[1]));
    }
    fn slide(self: &Rc<Self>, from: i32, dest: [i32; 2]) {
        self.position.settle.stop();
        let start = Instant::now();
        let weak = Rc::downgrade(self);
        self.position
            .slide
            .start(TimerMode::Repeated, Duration::from_millis(16), move || {
                let Some(s) = weak.upgrade() else { return };
                let Some(ui) = s.ui.upgrade() else { return };
                let t = (start.elapsed().as_secs_f64() / 0.12).min(1.);
                let x = dest[0] as f64 + (from - dest[0]) as f64 * (1. - t).powi(3);
                ui.window()
                    .with_winit_window(|w| s.move_transient(w, [x.round() as i32, dest[1]]));
                if t >= 1. {
                    s.position.slide.stop();
                }
            });
    }
    pub fn edge_enter(self: &Rc<Self>) {
        self.position.inside.set(true);
        self.position.hide.stop();
        if let Some(p) = self.position.tucked.take() {
            if let Some(ui) = self.ui.upgrade() {
                ui.window().with_winit_window(|w| {
                    if let Ok(current) = w.outer_position() {
                        self.slide(current.x, p);
                    } else {
                        self.move_transient(w, p);
                    }
                });
                self.refresh(&ui, crate::Refresh::View);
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
                    || ui.get_passthrough()
                    || s.position.is_tucked()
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
                    s.slide(p.x, [x, p.y]);
                });
                if s.position.is_tucked() {
                    s.refresh(&ui, crate::Refresh::View);
                }
            },
        );
    }
    // Click-through is session-only. A second launch must always regain
    // pointer input, including when no tray host is present.
    pub fn set_passthrough(self: &Rc<Self>, ui: &App, enabled: bool) {
        if enabled && self.instance.borrow().is_none() {
            return;
        }
        self.edge_enter();
        if ui
            .window()
            .with_winit_window(|w| w.set_cursor_hittest(!enabled).is_ok())
            != Some(true)
        {
            self.feedback(ui, tr("window.unsupported"));
            return;
        }
        self.position.input_changed.set(true);
        ui.set_passthrough(enabled);
        if enabled && ui.get_settings() {
            self.toggle_settings(ui);
        }
        self.feedback(
            ui,
            if enabled {
                tr("window.passing")
            } else {
                tr("window.restored")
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
