use crate::{collectors::summary::now, App, Session};
use slint::TimerMode;
use std::{
    rc::Rc,
    time::{Duration, Instant},
};

pub struct Focus {
    minutes: u64,
    remaining: Duration,
    deadline: Option<Instant>,
}
impl Focus {
    pub fn new(minutes: u64) -> Self {
        Self {
            minutes,
            remaining: Duration::from_secs(minutes * 60),
            deadline: None,
        }
    }
    fn tick(&mut self, t: Instant) -> bool {
        if let Some(end) = self.deadline {
            self.remaining = end.saturating_duration_since(t);
            if self.remaining.is_zero() {
                *self = Self::new(self.minutes);
                return true;
            }
        }
        false
    }
    fn paused(&self) -> bool {
        self.deadline.is_none() && self.remaining < Duration::from_secs(self.minutes * 60)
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
}

impl Session {
    pub(super) fn focus_action(self: &Rc<Self>, ui: &App, action: &str) {
        let mut f = self.focus.borrow_mut();
        let before = f.minutes;
        let done = f.action(action, now());
        ui.set_focus_minutes(f.minutes as i32);
        ui.set_focus_label(f.label().into());
        ui.set_focusing(f.deadline.is_some());
        ui.set_focus_paused(f.paused());
        ui.set_focus_remaining(f.fraction());
        if before != f.minutes {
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
        if done {
            self.remind(ui, "专注时间到，休息一下", true);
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
