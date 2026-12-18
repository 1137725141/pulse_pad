use crate::{collectors::summary::now, memo, App, Session, TaskClock};
use slint::TimerMode;
use std::{
    rc::Rc,
    time::{Duration, Instant},
};

pub struct Focus {
    minutes: u64,
    remaining: Duration,
    deadline: Option<Instant>,
    link: Option<Link>,
}

#[derive(Clone, Copy)]
struct Link {
    work: u64,
    rest: bool,
    finished: bool,
}
impl Focus {
    pub fn new(minutes: u64) -> Self {
        Self {
            minutes,
            remaining: Duration::from_secs(minutes * 60),
            deadline: None,
            link: None,
        }
    }
    fn start_task(work: u64, rest: bool, t: Instant) -> Self {
        let mut f = Self::new(if rest { 5 } else { work });
        f.link = Some(Link {
            work,
            rest,
            finished: false,
        });
        f.deadline = Some(t + f.remaining);
        f
    }
    fn tick(&mut self, t: Instant) -> bool {
        if let Some(end) = self.deadline {
            self.remaining = end.saturating_duration_since(t);
            if self.remaining.is_zero() {
                if let Some(link) = &mut self.link {
                    link.finished = true;
                    self.deadline = None;
                } else {
                    *self = Self::new(self.minutes);
                }
                return true;
            }
        }
        false
    }
    fn paused(&self) -> bool {
        self.deadline.is_none()
            && !self.remaining.is_zero()
            && self.remaining < Duration::from_secs(self.minutes * 60)
    }
    fn fraction(&self) -> f32 {
        self.remaining.as_secs_f32() / (self.minutes * 60) as f32
    }
    fn label(&self) -> String {
        let seconds = self.remaining.as_millis().div_ceil(1000);
        format!("{:02}:{:02}", seconds / 60, seconds % 60)
    }
    fn action(&mut self, action: &str, t: Instant) -> bool {
        if self.tick(t) {
            return true;
        }
        if let Some(link) = self.link {
            if link.finished && matches!(action, "again" | "rest") {
                *self = Self::start_task(link.work, action == "rest", t);
                return false;
            }
            if link.finished || action != "toggle" {
                return false;
            }
        }
        match action {
            "reset" => *self = Self::new(self.minutes),
            "toggle" if self.deadline.is_some() => self.deadline = None,
            "toggle" => self.deadline = Some(t + self.remaining),
            value => {
                if let Ok(minutes @ 1..=99) = value.parse::<u64>() {
                    *self = Self::new(minutes);
                }
            }
        }
        false
    }

    fn publish(&self, ui: &App) {
        ui.set_focus_minutes(self.minutes as i32);
        ui.set_focus_label(self.label().into());
        ui.set_focusing(self.deadline.is_some());
        ui.set_focus_paused(self.paused());
        ui.set_focus_remaining(self.fraction());
    }
}

fn today() -> u32 {
    crate::collectors::traffic::date(memo::now() / 1000).unwrap_or_default()
}

impl Session {
    pub(super) fn publish_task_clock(&self, ui: &App, memo: &memo::Memo) {
        let mut f = self.focus.borrow_mut();
        let mut clock = TaskClock {
            rounds: if memo.today_focus.is_some_and(|(day, _)| day == today()) {
                memo.rounds.min(i32::MAX as u32) as i32
            } else {
                0
            },
            today: memo
                .today_focus
                .filter(|(d, _)| *d == today())
                .map_or(0, |(_, n)| n.min(i32::MAX as u32) as i32),
            ..Default::default()
        };
        if let Some(link) = f.link {
            if let Some((i, task)) = memo
                .tasks
                .iter()
                .enumerate()
                .find(|(_, t)| t.linked && !t.done)
            {
                clock.task = (i + 1) as i32;
                clock.title = if ui.get_masked() {
                    "专注中"
                } else {
                    &task.text
                }
                .into();
                clock.work = link.work as i32;
                clock.rest = link.rest;
                clock.finished = link.finished;
            } else {
                self.focus_clock.stop();
                *f = Focus::new(self.cfg.borrow().focus_minutes);
                f.publish(ui);
            }
        }
        if clock != ui.get_task_clock() {
            ui.set_task_clock(clock);
        }
    }

    pub(super) fn link_task(self: &Rc<Self>, ui: &App, index: i32, minutes: i32, replace: bool) {
        if !ui.get_pad() || ui.get_settings() || ui.get_masked() || !(1..=99).contains(&minutes) {
            return;
        }
        {
            let mut memo = self.memo.borrow_mut();
            let Some(task) = memo.tasks.get(index as usize).filter(|t| !t.done) else {
                return;
            };
            let mut f = self.focus.borrow_mut();
            let resume = task.linked && f.link.is_some() && !replace;
            if !resume {
                if !replace && (f.deadline.is_some() || f.paused() || f.link.is_some()) {
                    return;
                }
                for (i, task) in memo.tasks.iter_mut().enumerate() {
                    task.linked = i == index as usize;
                }
                *f = Focus::start_task(minutes as u64, false, now());
                self.focus_clock.stop();
            }
        }
        self.focus_action(ui, "link");
        if !ui.get_mini() {
            self.desktop_action(ui, "mini");
        }
    }

    pub(super) fn focus_action(self: &Rc<Self>, ui: &App, action: &str) {
        self.focus_action_at(ui, action, now());
    }

    pub(super) fn focus_action_at(self: &Rc<Self>, ui: &App, action: &str, t: Instant) {
        let mut f = self.focus.borrow_mut();
        let linked = f.link.is_some();
        if action == "complete" {
            if !f.link.is_some_and(|l| l.finished) || ui.get_masked() {
                return;
            }
            drop(f);
            let index = self
                .memo
                .borrow()
                .tasks
                .iter()
                .position(|t| t.linked && !t.done);
            if let Some(idx) = index {
                self.task_action(ui, idx as i32, "done");
            }
            return;
        }
        let before = f.minutes;
        let done = if linked && action == "reset" {
            *f = Focus::new(self.cfg.borrow().focus_minutes);
            for task in &mut self.memo.borrow_mut().tasks {
                task.linked = false;
            }
            false
        } else {
            f.action(action, t)
        };
        let link = f.link;
        f.publish(ui);
        if !linked && before != f.minutes {
            self.cfg.borrow_mut().focus_minutes = f.minutes;
            self.save_config(ui);
        }
        if f.deadline.is_none() {
            self.focus_clock.stop();
        } else if !self.focus_clock.running() {
            let weak = Rc::downgrade(self);
            self.focus_clock
                .start(TimerMode::Repeated, Duration::from_secs(1), move || {
                    if let Some(s) = weak.upgrade() {
                        if let Some(w) = s.ui.upgrade() {
                            s.focus_action(&w, "tick");
                        }
                    }
                });
        }
        drop(f);
        if done {
            if !link.is_some_and(|l| l.rest) {
                let mut memo = self.memo.borrow_mut();
                let minutes = before as u32;
                if link.is_some() {
                    if let Some(t) = memo.tasks.iter_mut().find(|t| t.linked && !t.done) {
                        t.focused_minutes = t.focused_minutes.saturating_add(minutes);
                    }
                }
                let date = today();
                let prev = memo.today_focus.filter(|(d, _)| *d == date);
                memo.rounds = prev.map_or(1, |_| memo.rounds.saturating_add(1));
                memo.today_focus = Some((date, prev.map_or(0, |(_, n)| n).saturating_add(minutes)));
                drop(memo);
                self.render_tasks(ui);
                self.schedule_save(ui);
            }
            self.remind(
                ui,
                if link.is_some_and(|l| l.rest) {
                    "休息结束，可以继续专注"
                } else {
                    "专注时间到，休息一下"
                },
                true,
            );
        }
        if (linked || link.is_some()) && (done || action != "tick") {
            self.publish_task_clock(ui, &self.memo.borrow());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ring_freezes_on_pause_and_refills_at_expiry() {
        let t = now();
        let mut f = Focus::new(25);
        f.action("toggle", t);
        f.action("toggle", t + Duration::from_secs(750));
        assert!(f.paused());
        assert_eq!(f.label(), "12:30");
        assert_eq!(f.fraction(), 0.5);
        let later = t + Duration::from_secs(3600);
        assert!(!f.tick(later));
        assert_eq!(f.fraction(), 0.5);
        f.action("toggle", later);
        assert!(f.tick(later + Duration::from_secs(750)));
        assert_eq!(f.fraction(), 1.);
        assert!(!f.paused());
    }

    #[test]
    fn pause_resume_switch_and_expire_once_even_after_sleep() {
        let t = now();
        let mut f = Focus::new(25);
        f.action("45", t);
        assert_eq!(f.label(), "45:00");
        f.action("toggle", t);
        f.action("toggle", t + Duration::from_secs(1));
        assert_eq!(f.label(), "44:59");
        f.action("toggle", t + Duration::from_secs(200));
        assert!(!f.tick(t + Duration::from_secs(2898)));
        assert!(f.tick(t + Duration::from_secs(2899)));
        assert!(!f.tick(t + Duration::from_secs(3000)));
        assert_eq!(f.label(), "45:00");
        f.action("toggle", t);
        f.action("reset", t);
        assert!(f.deadline.is_none());
    }
}
