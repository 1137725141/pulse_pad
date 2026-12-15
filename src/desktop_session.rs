use crate::WinitWindowAccessor;
use crate::{model, App, Refresh, Session};
use slint::{ComponentHandle, TimerMode};
use std::{
    rc::Rc,
    time::{Duration, Instant},
};
impl Session {
    pub(super) fn start_desktop(self: &Rc<Self>, ui: &App) {
        *self.desktop.borrow_mut() = Some(crate::desktop::Desktop::new(ui.as_weak()));
        let weak = Rc::downgrade(self);
        let mut poll = 0u8;
        self.desktop_clock
            .start(TimerMode::Repeated, Duration::from_millis(250), move || {
                let Some(s) = weak.upgrade() else { return };
                let Some(ui) = s.ui.upgrade() else { return };
                let toggle = s.instance.borrow().as_ref().is_some_and(|i| i.toggled());
                if toggle {
                    s.toggle_visible(&ui);
                }
                poll = poll.wrapping_add(1);
                if poll % 4 == 0 {
                    let text = s.desktop.borrow().as_ref().and_then(|d| d.clipboard());
                    if let Some(text) = text {
                        // Provisioning a VPS often involves copying a private value.
                        if !ui.get_vps_setup()
                            && text.trim() != crate::remote::SETUP.trim()
                            && !s
                                .cfg
                                .borrow()
                                .remote_hosts
                                .iter()
                                .any(|h| h.inline_key.as_deref() == Some(text.trim()))
                            && s.clipboard.borrow_mut().record(&text)
                        {
                            s.publish_clipboard(&ui);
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
        if Self::visible(ui) {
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
        let saved = self.cfg.borrow().window_position;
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
    pub(super) fn publish_clipboard(&self, ui: &App) {
        // Limit display strings. The original bounded texts stay in the history.
        ui.set_clips(model(
            self.clipboard
                .borrow()
                .0
                .iter()
                .map(|s| {
                    s.chars()
                        .take(180)
                        .collect::<String>()
                        .replace(['\n', '\r'], " ")
                        .into()
                })
                .collect(),
        ));
    }
    pub(super) fn clipboard_action(self: &Rc<Self>, ui: &App, index: i32, action: &str) {
        if action == "clear" {
            self.clipboard.borrow_mut().0.clear();
            self.publish_clipboard(ui);
            return;
        }
        let Some(text) = self.clipboard.borrow().0.get(index as usize).cloned() else {
            return;
        };
        match action {
            "copy" => self.copy_note(ui, &text),
            "task" => {
                self.memo.borrow_mut().add(&text);
                self.render_tasks(ui);
                self.schedule_save(ui);
                self.feedback(ui, "已转为待办");
            }
            "note" => {
                self.memo
                    .borrow_mut()
                    .new_note(text, false, crate::memo::now());
                self.show_note_list(ui);
                self.schedule_save(ui);
                self.feedback(ui, "已转为笔记");
            }
            _ => {}
        }
    }
    pub(super) fn reset_confirmation(&self, ui: &App) {
        self.confirmation.borrow_mut().clear();
        self.confirm_timer.stop();
        ui.set_confirm_pid(0);
    }
    pub(super) fn publish_pids(&self, ui: &App) {
        ui.set_detail_pids(model(if self.selected.get() != 0 || ui.get_grouped() {
            Vec::new()
        } else {
            self.identities
                .borrow()
                .iter()
                .map(|id| if id.allowed() { id.pid } else { 0 })
                .collect()
        }));
    }
    pub(super) fn terminate(self: &Rc<Self>, ui: &App, row: i32) {
        if self.selected.get() != 0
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
    fn feedback(&self, ui: &App, text: &str) {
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
                d.notify(text);
            }
        }
        if Self::visible(ui) {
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
