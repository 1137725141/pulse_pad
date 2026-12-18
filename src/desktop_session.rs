use crate::WinitWindowAccessor;
use crate::{update_rows_in_place, App, Refresh, Session};
use slint::{ComponentHandle, TimerMode};
use std::{
    rc::Rc,
    time::{Duration, Instant},
};
impl Session {
    pub(super) fn start_desktop(self: &Rc<Self>, ui: &App) {
        *self.desktop.borrow_mut() = Some(crate::desktop::Desktop::new(ui.as_weak()));
        if ui.get_masked() {
            if let Some(d) = self.desktop.borrow().as_ref() {
                d.set_clipboard_paused(true);
            }
        }
        let weak = Rc::downgrade(self);
        let mut poll = 0u8;
        let mut last_minute = 0;
        self.sync_privacy(ui, crate::memo::now());
        self.check_due(ui, crate::memo::now());
        self.desktop_clock
            .start(TimerMode::Repeated, Duration::from_millis(500), move || {
                let Some(s) = weak.upgrade() else { return };
                let Some(ui) = s.ui.upgrade() else { return };
                let toggle = s.instance.borrow().as_ref().is_some_and(|i| i.toggled());
                if toggle {
                    s.toggle_visible(&ui);
                }
                poll = poll.wrapping_add(1);
                if poll % 2 == 0 {
                    let now = crate::memo::now();
                    s.check_due(&ui, now);
                    if s.clipboard
                        .borrow_mut()
                        .expire(now, s.cfg.borrow().clip_minutes)
                    {
                        s.publish_clipboard(&ui);
                    }
                    if last_minute != now / 60_000 {
                        last_minute = now / 60_000;
                        if ui.get_task_clock().today > 0 {
                            s.publish_task_clock(&ui, &s.memo.borrow());
                        }
                    }
                    s.sync_privacy(&ui, now);
                    if !ui.get_masked() && ui.get_privacy_minutes() == 0 {
                        let text = s.desktop.borrow().as_ref().and_then(|d| d.clipboard());
                        if let Some(text) = text {
                            s.record_clipboard(&ui, &text);
                        }
                    }
                }
            });
    }
    fn visible(ui: &App) -> bool {
        ui.window().is_visible()
            && ui
                .window()
                .with_winit_window(|w| w.is_visible().unwrap_or(true))
                .unwrap_or(true)
    }
    fn toggle_visible(&self, ui: &App) {
        if self.position.is_tucked() && Self::visible(ui) {
            self.edge_enter();
            ui.window().with_winit_window(|w| w.focus_window());
        } else if Self::visible(ui) {
            let _ = ui.hide();
        } else {
            let _ = ui.show();
            self.occluded.set(false);
            self.restore_position(ui);
            Self::apply_pin(ui);
            let weak = ui.as_weak();
            // X11 window managers can discard the level during an unmap/map.
            slint::Timer::single_shot(Duration::from_millis(100), move || {
                if let Some(ui) = weak.upgrade() {
                    Session::apply_pin(&ui);
                }
            });
            ui.window().with_winit_window(|w| {
                w.set_minimized(false);
                w.focus_window();
            });
        }
        self.refresh(ui, Refresh::View);
    }
    pub(super) fn restore_position(&self, ui: &App) {
        let saved = self.saved_position(ui);
        if let Some(saved) = saved {
            ui.window().with_winit_window(|w| {
                let monitors: Vec<_> = w.available_monitors().collect();
                let screen = monitors
                    .iter()
                    .find(|m| {
                        let p = m.position();
                        let z = m.size();
                        saved[0] >= p.x
                            && saved[1] >= p.y
                            && i64::from(saved[0]) < i64::from(p.x) + i64::from(z.width)
                            && i64::from(saved[1]) < i64::from(p.y) + i64::from(z.height)
                    })
                    .or_else(|| monitors.first());
                if let Some(m) = screen {
                    let p = m.position();
                    let z = m.size();
                    let size = w.outer_size();
                    let pos = crate::desktop_state::clamp_position(
                        saved,
                        [p.x, p.y],
                        [z.width, z.height],
                        [size.width, size.height],
                    );
                    w.set_outer_position(crate::winit::dpi::PhysicalPosition::new(pos[0], pos[1]));
                }
            });
        }
    }
    pub(super) fn desktop_action(self: &Rc<Self>, ui: &App, action: &str) {
        match action {
            "toggle" => self.toggle_visible(ui),
            "mini" => {
                self.clear_trend(ui);
                self.reset_drawer(ui);
                ui.set_mini(!ui.get_mini());
                crate::window_geometry::resize(ui.window(), ui.get_frame_height());
                self.restore_position(ui);
                self.refresh(ui, Refresh::View);
            }
            "quit" => self.close(ui, true),
            _ => {}
        }
    }
    pub(super) fn close(&self, ui: &App, force: bool) {
        if !self.flush(ui) {
            return;
        }
        let tray = self
            .desktop
            .borrow()
            .as_ref()
            .is_some_and(|d| d.available());
        if !force && self.cfg.borrow().close_to_tray && tray {
            let _ = ui.hide();
            self.refresh(ui, Refresh::View);
        } else {
            let _ = slint::quit_event_loop();
        }
    }
    pub(super) fn reset_confirmation(&self, ui: &App) {
        self.confirmation.borrow_mut().clear();
        self.confirm_timer.stop();
        ui.set_confirm_pid(0);
    }
    pub(super) fn publish_pids(&self, ui: &App) {
        // Keep the action delegates and their hover state on unchanged rows.
        let ids = self.identities.borrow();
        let visible = self.selected.get() == 0 && !ui.get_grouped() && !ui.get_masked();
        let shown = if visible { ids.as_slice() } else { &[] };
        update_rows_in_place(
            &self.detail_pids,
            shown.iter().map(|id| if id.allowed() { id.pid } else { 0 }),
        );
    }
    pub(super) fn terminate(self: &Rc<Self>, ui: &App, row: i32) {
        if self.selected.get() != 0
            || ui.get_masked()
            || ui.get_grouped()
            || !matches!(ui.get_drawer_key().as_str(), "cpu" | "memory")
        {
            return;
        }
        let Some(who) = self
            .identities
            .borrow()
            .get(row as usize)
            .copied()
            .filter(|id| id.allowed())
        else {
            return;
        };
        // An armed PID keeps its birth identity even when the ranking changes.
        if self.confirmation.borrow_mut().click(who, Instant::now()) {
            ui.set_confirm_pid(0);
            self.confirm_timer.stop();
            self.feedback(
                ui,
                &match crate::process_control::terminate(who) {
                    Ok(()) => "已发送结束请求".into(),
                    Err(e) => e,
                },
            );
        } else {
            ui.set_confirm_pid(who.pid);
            let weak = Rc::downgrade(self);
            self.confirm_timer
                .start(TimerMode::SingleShot, Duration::from_secs(3), move || {
                    if let Some(s) = weak.upgrade() {
                        s.confirmation.borrow_mut().clear();
                        if let Some(ui) = s.ui.upgrade() {
                            ui.set_confirm_pid(0);
                        }
                    }
                });
        }
    }
    pub(super) fn feedback(&self, ui: &App, text: &str) {
        ui.set_feedback(text.into());
        let weak = ui.as_weak();
        self.feedback_timer
            .start(TimerMode::SingleShot, Duration::from_secs(3), move || {
                if let Some(ui) = weak.upgrade() {
                    ui.set_feedback("".into());
                }
            });
    }
    pub(super) fn check_alerts(&self, ui: &App) {
        if !self.cfg.borrow().alerts_enabled {
            return;
        }
        let monitor = self.monitor.borrow();
        let summary = &monitor.latest;
        for text in self.alerts.borrow_mut().sample(
            summary.temperature,
            summary.memory.map(|m| m.percent()),
            summary.storage.map(|s| s.free_percent),
            Instant::now(),
        ) {
            self.remind(ui, text, false);
        }
    }
    pub(super) fn remind(&self, ui: &App, text: &str, always_notify: bool) {
        if always_notify || ui.get_mini() || !Self::visible(ui) {
            if let Some(d) = self.desktop.borrow().as_ref() {
                d.notify(if ui.get_masked() {
                    "有新的提醒，内容已遮罩"
                } else {
                    text
                });
            }
        }
        if self.position.is_tucked() && Self::visible(ui) {
            self.edge_enter();
            ui.window().with_winit_window(|w| w.focus_window());
        } else if Self::visible(ui) {
            ui.set_alert_pulse(true);
            let weak = ui.as_weak();
            self.alert_timer
                .start(TimerMode::SingleShot, Duration::from_secs(3), move || {
                    if let Some(ui) = weak.upgrade() {
                        ui.set_alert_pulse(false);
                    }
                });
        }
    }
}
