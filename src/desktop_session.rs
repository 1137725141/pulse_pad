use crate::i18n::tr;
use crate::WinitWindowAccessor;
use crate::{update_rows_in_place, App, Refresh, Session};
use slint::{ComponentHandle, TimerMode};
use std::{
    rc::Rc,
    time::{Duration, Instant},
};
impl Session {
    pub(super) fn start_desktop(self: &Rc<Self>, ui: &App) {
        self.sync_privacy(ui, crate::memo::now());
        let d = crate::desktop::Desktop::new(ui.as_weak());
        d.set_clipboard_paused(ui.get_masked() || ui.get_privacy_minutes() > 0);
        *self.desktop.borrow_mut() = Some(d);
        self.housekeeping(ui);
        #[cfg(target_os = "macos")]
        self.schedule_pasteboard(ui, false);
    }

    pub(super) fn read_clipboard(&self, ui: &App, generation: i32) {
        let text = if !self.locked.get() && !ui.get_masked() && ui.get_privacy_minutes() == 0 {
            self.desktop
                .borrow()
                .as_ref()
                .and_then(|d| d.clipboard(generation))
        } else {
            None
        };
        if let Some(text) = text.as_ref() {
            self.record_clipboard(ui, text);
        }
        #[cfg(target_os = "macos")]
        self.schedule_pasteboard(ui, text.is_some());
    }

    // AppKit supplies a generation counter. Fast polls are confined to the
    // clipboard view and short bursts following a copy.
    #[cfg(target_os = "macos")]
    fn schedule_pasteboard(&self, ui: &App, changed: bool) {
        if changed {
            self.pasteboard_fast
                .set(Some(Instant::now() + Duration::from_secs(4)));
        }
        if ui.get_masked() || ui.get_privacy_minutes() != 0 || self.locked.get() {
            self.pasteboard_timer.stop();
            return;
        }
        let fast = self
            .pasteboard_fast
            .get()
            .is_some_and(|until| Instant::now() < until)
            || (ui.get_pad()
                && !ui.get_mini()
                && !ui.get_settings()
                && ui.get_clipboard_tab()
                && Self::visible(ui));
        if !fast && self.clock.interval() == Duration::from_secs(1) {
            // Fold idle checks into the sampler. No second timer on the
            // default dashboard or in Mini.
            self.pasteboard_timer.stop();
            return;
        }
        let delay = if fast { 140 } else { 1000 };
        let weak = ui.as_weak();
        self.pasteboard_timer.start(
            TimerMode::SingleShot,
            Duration::from_millis(delay),
            move || {
                if let Some(ui) = weak.upgrade() {
                    ui.invoke_clip_ready(0);
                }
            },
        );
    }

    // The regular monitor clock handles suspend and wall-clock jumps. Only
    // arm an extra wake if a deadline falls before the next regular sample.
    pub(super) fn arm_deadline(&self, ui: &App, now: u64) {
        if self.desktop.borrow().is_none() {
            return;
        }
        let cfg = self.cfg.borrow();
        let expiration = matches!(cfg.clip_minutes, 10 | 60)
            .then(|| {
                self.clipboard
                    .borrow()
                    .0
                    .iter()
                    .map(|(_, t)| t.saturating_add(cfg.clip_minutes * 60_000))
                    .min()
            })
            .flatten();
        let wake = [self.next_due.get(), expiration, cfg.clipboard_pause_until]
            .into_iter()
            .flatten()
            .min();
        let delay = wake.map(|at| Duration::from_millis(at.saturating_sub(now)));
        if let Some(delay) = delay.filter(|d| *d < self.clock.interval()) {
            let weak = ui.as_weak();
            self.deadline_timer
                .start(TimerMode::SingleShot, delay, move || {
                    if let Some(ui) = weak.upgrade() {
                        ui.invoke_maintenance();
                    }
                });
        } else {
            self.deadline_timer.stop();
        }
    }
    pub(super) fn housekeeping(&self, ui: &App) {
        let now = crate::memo::now();
        self.check_due(ui, now);
        let minutes = self.cfg.borrow().clip_minutes;
        if self.clipboard.borrow_mut().expire(now, minutes) {
            self.publish_clipboard(ui);
        }
        let day = crate::collectors::traffic::date(now / 1000);
        if self.last_day.replace(day) != day {
            self.publish_task_clock(ui, &self.memo.borrow());
        }
        self.sync_privacy(ui, now);
        self.arm_deadline(ui, now);
        #[cfg(target_os = "macos")]
        if !self.pasteboard_timer.running() {
            self.read_clipboard(ui, 0);
        }
    }
    fn visible(ui: &App) -> bool {
        ui.window().is_visible()
            && ui
                .window()
                .with_winit_window(|w| w.is_visible().unwrap_or(true))
                .unwrap_or(true)
    }
    fn toggle_visible(self: &Rc<Self>, ui: &App) {
        if ui.get_passthrough() {
            self.set_passthrough(ui, false);
            if Self::visible(ui) {
                ui.window().with_winit_window(|w| w.focus_window());
                return;
            }
        }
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
                    self.restore_anchor(saved, pos, [p.x, p.y], [z.width, z.height]);
                    self.move_transient(w, pos);
                }
            });
        }
    }
    pub(super) fn desktop_action(self: &Rc<Self>, ui: &App, action: &str) {
        if ui.get_installing() && !matches!(action, "lock" | "unlock") {
            return;
        }
        match action {
            "instance" => {
                if self.instance.borrow().as_ref().is_some_and(|i| i.toggled()) {
                    self.toggle_visible(ui);
                }
            }
            "lock" | "unlock" => {
                let locked = action == "lock";
                if self.locked.replace(locked) != locked {
                    if let Some(d) = self.desktop.borrow().as_ref() {
                        d.set_clipboard_paused(
                            locked || ui.get_masked() || ui.get_privacy_minutes() != 0,
                        );
                    }
                    #[cfg(target_os = "macos")]
                    self.schedule_pasteboard(ui, false);
                    self.refresh(ui, Refresh::View);
                }
            }
            "passthrough" => self.set_passthrough(ui, !ui.get_passthrough()),
            "toggle" => self.toggle_visible(ui),
            "mini" => {
                self.suspend_panels(ui);
                ui.set_mini(!ui.get_mini());
                let size = crate::window_geometry::resize(ui.window(), ui.get_frame_height());
                // A window manager may report a drag only on the next resize.
                // Use the live frame and drawer anchor while the panel is visible.
                if Self::visible(ui) && !self.position.is_tucked() {
                    self.fit_frame(ui, size);
                } else {
                    self.restore_position(ui);
                }
                self.refresh(ui, Refresh::View);
            }
            "quit" => self.close(ui, true),
            _ => {}
        }
    }
    pub(super) fn close(&self, ui: &App, force: bool) {
        if ui.get_installing() {
            return;
        }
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
            self.quit();
        }
    }

    pub(super) fn quit(&self) {
        self.clock.stop();
        // The session can outlive the window (including during an update).
        // Join the ledger writer, drain its final samples and save the latest
        // totals before handing off the event loop and the singleton lock.
        let traffic = self.sampler.borrow_mut().traffic.take();
        drop(traffic);
        let _ = slint::quit_event_loop();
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
            || self.follows.borrow().visible()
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
                    Ok(()) => tr("process.sent").into(),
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
    pub(super) fn check_alerts(&self, ui: &App, now: Instant) {
        if !self.cfg.borrow().alerts_enabled {
            return;
        }
        let monitor = self.monitor.borrow();
        let summary = &monitor.latest;
        for text in self.alerts.borrow_mut().sample(
            summary.temperature,
            summary.memory,
            self.cfg.borrow().pressure_alerts,
            summary.storage.map(|s| s.free_percent),
            now,
        ) {
            self.remind(ui, text, false);
        }
    }
    pub(super) fn remind(&self, ui: &App, text: &str, always_notify: bool) {
        let visible = Self::visible(ui)
            && !self.position.is_tucked()
            && !self.locked.get()
            && !self.occluded.get();
        if always_notify || ui.get_mini() || !visible {
            if let Some(d) = self.desktop.borrow().as_ref() {
                d.notify(if ui.get_masked() || self.locked.get() {
                    tr("privacy.notification")
                } else {
                    text
                });
            }
        }
        if visible {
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
