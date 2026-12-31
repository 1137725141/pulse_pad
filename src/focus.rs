use crate::i18n::tr;
use crate::{collectors::summary::now, memo, App, Session, TaskClock};
use slint::TimerMode;
use std::{
    rc::Rc,
    time::{Duration, Instant},
};

pub struct Focus {
    minutes: u64,
    remaining: Duration,
    state: State,
    link: Option<Link>,
}

#[derive(Clone, Copy)]
enum State {
    Stopped,
    Running(Instant),
    Paused,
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
            state: State::Stopped,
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
        f.state = State::Running(t + f.remaining);
        f
    }
    fn tick(&mut self, t: Instant) -> bool {
        if let State::Running(end) = self.state {
            self.remaining = end.saturating_duration_since(t);
            if self.remaining.is_zero() {
                if let Some(link) = &mut self.link {
                    link.finished = true;
                    self.state = State::Stopped;
                } else {
                    *self = Self::new(self.minutes);
                }
                return true;
            }
        }
        false
    }
    fn running(&self) -> bool {
        matches!(self.state, State::Running(_))
    }
    fn paused(&self) -> bool {
        matches!(self.state, State::Paused)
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
            "toggle" if self.running() => self.state = State::Paused,
            "toggle" => self.state = State::Running(t + self.remaining),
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
        ui.set_focusing(self.running());
        ui.set_focus_paused(self.paused());
        ui.set_focus_remaining(self.fraction());
    }
}

fn recent_days(mut at: u64) -> [u32; 7] {
    use crate::collectors::traffic::{date, periods};
    let mut dates = [0; 7];
    for slot in dates.iter_mut().rev() {
        *slot = date(at).unwrap_or_default();
        let Some((midnight, _)) = periods(at) else {
            break;
        };
        at = midnight.saturating_sub(1);
    }
    dates
}

impl memo::Memo {
    fn day_focus(&self, date: u32) -> (u32, u32) {
        self.focus_days.get(&date).copied().unwrap_or_else(|| {
            self.today_focus
                .filter(|&(day, _)| day == date)
                .map_or((0, 0), |(_, n)| (self.rounds, n))
        })
    }

    fn complete_focus(&mut self, minutes: u32, at: u64) {
        let days = recent_days(at);
        let date = days[6];
        if let Some((d, m)) = self.today_focus {
            self.focus_days.entry(d).or_insert((self.rounds, m));
        }
        self.focus_days.retain(|day, _| days.contains(day));
        let row = self.focus_days.entry(date).or_default();
        row.0 = row.0.saturating_add(1);
        row.1 = row.1.saturating_add(minutes);
        self.rounds = row.0;
        self.today_focus = Some((date, row.1));
    }
}

impl Session {
    pub(super) fn publish_task_clock(&self, ui: &App, memo: &memo::Memo) {
        let mut f = self.focus.borrow_mut();
        use slint::Model;
        let days = recent_days(memo::now() / 1000);
        let counts = days.map(|d| memo.day_focus(d));
        let total = counts.iter().fold((0u32, 0u32), |(sr, sm), &(r, m)| {
            (sr.saturating_add(r), sm.saturating_add(m))
        });
        let limit = |v: u32| v.min(i32::MAX as u32) as i32;
        let mut clock = TaskClock {
            rounds: limit(counts[6].0),
            today: limit(counts[6].1),
            week_rounds: limit(total.0),
            week_minutes: limit(total.1),
            ..Default::default()
        };
        let peak = counts.iter().map(|&(_, m)| m).max().unwrap_or(0).max(1);
        let rows = days
            .iter()
            .zip(counts)
            .map(|(day, (rounds, minutes))| crate::FocusDay {
                date: (day % 100) as i32,
                rounds: limit(rounds),
                minutes: limit(minutes),
                fraction: minutes as f32 / peak as f32,
            })
            .collect::<Vec<_>>();
        if !ui.get_focus_week().iter().eq(rows.iter().cloned()) {
            ui.set_focus_week(crate::model(rows));
        }
        if let Some(link) = f.link {
            if let Some((i, task)) = memo
                .tasks
                .iter()
                .enumerate()
                .find(|(_, t)| t.linked && !t.done)
            {
                clock.task = (i + 1) as i32;
                clock.title = if ui.get_masked() {
                    tr("focus.active")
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
                if !replace && (f.running() || f.paused() || f.link.is_some()) {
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
        if !f.running() {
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
                memo.complete_focus(minutes, memo::now() / 1000);
                drop(memo);
                self.render_tasks(ui);
                self.schedule_save(ui);
            }
            self.remind(
                ui,
                if link.is_some_and(|l| l.rest) {
                    tr("focus.break_over")
                } else {
                    tr("focus.time_up")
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
    fn week_includes_previous_version_today_and_expires_older_calendar_days() {
        let current = memo::now() / 1000;
        let days = recent_days(current);
        let mut m = memo::Memo {
            today_focus: Some((days[5], 50)),
            rounds: 2,
            ..Default::default()
        };
        m.focus_days.insert(20000101, (10, 250));
        m.complete_focus(25, current);
        m.complete_focus(45, current);
        assert_eq!(m.day_focus(days[6]), (2, 70));
        assert_eq!(m.day_focus(days[5]), (2, 50));
        assert_eq!(m.focus_days.len(), 2);
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("memos.json");
        m.save(&p).unwrap();
        assert_eq!(memo::Memo::load(&p).unwrap(), m);
    }
    #[test]
    fn pause_in_the_starting_clock_tick_preserves_the_entire_round() {
        let t = now();
        let mut standalone = Focus::new(25);
        standalone.action("toggle", t);
        for mut f in [standalone, Focus::start_task(25, false, t)] {
            f.action("toggle", t);
            assert!(f.paused() && !f.running());
            let resume = t + Duration::from_secs(3000);
            assert!(!f.tick(resume));
            assert_eq!(f.label(), "25:00");
            f.action("toggle", resume);
            assert!(!f.paused() && f.running());
            assert!(f.tick(resume + Duration::from_secs(1500)));
            assert!(!f.running() && !f.paused());
        }
    }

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
        assert!(!f.running() && !f.paused());
    }
}
