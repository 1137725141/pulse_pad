//! Appointments use local calendar dates in the editor and Unix
//! milliseconds on disk. Round-trip through libc to reject invalid local times.
use super::{local_date, Memo};
use crate::ReminderDraft;

pub(crate) fn draft(at: u64, tomorrow: bool) -> ReminderDraft {
    let Some(mut t) = local_date(at) else {
        return ReminderDraft::default();
    };
    if tomorrow {
        t.tm_mday += 1;
        t.tm_isdst = -1;
        // Normalize calendar days, including month rollovers and DST.
        if unsafe { crate::memo::mktime(&mut t) } < 0 {
            return ReminderDraft::default();
        }
    }
    ReminderDraft {
        recurrence: 0,
        date: format!(
            "{:04}-{:02}-{:02}",
            t.tm_year + 1900,
            t.tm_mon + 1,
            t.tm_mday
        )
        .into(),
        time: format!("{:02}:{:02}", t.tm_hour, t.tm_min).into(),
    }
}

pub(crate) fn label(at: u64) -> String {
    let Some(t) = local_date(at) else {
        return String::new();
    };
    format!(
        "{} {:02}:{:02}",
        crate::i18n::short_date((t.tm_mon + 1) as u32, t.tm_mday as u32),
        t.tm_hour,
        t.tm_min
    )
}

fn number(s: &str, width: usize) -> Option<i32> {
    if s.len() != width || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

fn parse(date: &str, time: &str) -> Option<u64> {
    let (y, rest) = date.trim().split_once('-')?;
    let (m, d) = rest.split_once('-')?;
    let (h, min) = time.trim().split_once(':')?;
    let year = number(y, 4)?;
    if year < 1970 {
        return None;
    }
    let expected = (
        year - 1900,
        number(m, 2)? - 1,
        number(d, 2)?,
        number(h, 2)?,
        number(min, 2)?,
    );
    let mut t = local_date(0)?;
    (t.tm_year, t.tm_mon, t.tm_mday, t.tm_hour, t.tm_min) = expected;
    t.tm_sec = 0;
    t.tm_isdst = -1;
    let secs = u64::try_from(unsafe { crate::memo::mktime(&mut t) }).ok()?;
    ((t.tm_year, t.tm_mon, t.tm_mday, t.tm_hour, t.tm_min) == expected).then_some(secs * 1000)
}

// Skip missed dates in one step, normalizing local calendar days through libc.
pub(crate) fn next(at: u64, now: u64, kind: u8) -> Option<u64> {
    if !(1..=3).contains(&kind) {
        return None;
    }
    let original = local_date(at)?;
    let today = local_date(now)?;
    for offset in 0..=7 {
        let mut day = today;
        day.tm_mday += offset;
        day.tm_hour = original.tm_hour;
        day.tm_min = original.tm_min;
        day.tm_sec = 0;
        day.tm_isdst = -1;
        let stamp = u64::try_from(unsafe { crate::memo::mktime(&mut day) })
            .ok()?
            .checked_mul(1000)?;
        if stamp > now
            && (kind != 2 || (1..=5).contains(&day.tm_wday))
            && (kind != 3 || day.tm_wday == original.tm_wday)
        {
            return Some(stamp);
        }
    }
    None
}
impl super::Task {
    pub fn deadline(&self) -> Option<u64> {
        self.remind_at.into_iter().chain(self.snooze_at).min()
    }
    pub fn snooze(&mut self, now: u64, minutes: u64) -> bool {
        if self.done || !matches!(minutes, 10 | 60) {
            return false;
        }
        let Some(wake) = now.checked_add(minutes * 60_000) else {
            return false;
        };
        // Keep a separate one-shot alarm. If it overtakes a scheduled
        // occurrence, advance that occurrence from its original wall time.
        if let Some(at) = self.remind_at.filter(|&at| at <= wake) {
            self.remind_at = next(at, wake, self.recurrence);
        }
        self.snooze_at = Some(wake);
        true
    }
}
impl Memo {
    pub fn set_reminder(
        &mut self,
        index: usize,
        date: &str,
        time: &str,
        now: u64,
    ) -> Result<(), &'static str> {
        let task = self
            .tasks
            .get_mut(index)
            .filter(|t| !t.done)
            .ok_or("reminder.gone")?;
        if date.is_empty() && time.is_empty() {
            task.remind_at = None;
        } else {
            let at = parse(date, time).ok_or("reminder.invalid")?;
            if at <= now {
                return Err("reminder.future");
            }
            task.remind_at = Some(at);
        }
        task.snooze_at = None;
        Ok(())
    }

    pub fn due(&mut self, now: u64) -> Option<String> {
        let mut count = 0;
        let mut first = String::new();
        for task in &mut self.tasks {
            if !task.done && task.deadline().is_some_and(|at| at <= now) {
                if task.remind_at.is_some_and(|at| at <= now) {
                    task.remind_at = task.remind_at.and_then(|at| next(at, now, task.recurrence));
                }
                if task.snooze_at.is_some_and(|at| at <= now) {
                    task.snooze_at = None;
                }
                if count == 0 {
                    first = task
                        .text
                        .chars()
                        .filter(|c| !c.is_control())
                        .take(72)
                        .collect();
                }
                count += 1;
            }
        }
        match count {
            0 => None,
            1 => Some(msg!("reminder.notification", first = first)),
            _ => Some(msg!("reminder.due", count = count, first = first)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn snooze_survives_restart_without_drifting_recurrence() {
        let friday = parse("2026-12-18", "12:00").unwrap();
        let mut m = Memo::default();
        m.add("check");
        m.tasks[0].remind_at = Some(friday);
        m.tasks[0].recurrence = 2;
        assert!(m.tasks[0].snooze(friday - 60_000, 10));
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("memos.json");
        m.save(&p).unwrap();
        let mut m = Memo::load(&p).unwrap();
        assert!(m.due(friday).is_none());
        assert!(m.due(friday + 540_000).is_some());
        assert!(m.due(friday + 540_000).is_none());
        assert_eq!(m.tasks[0].deadline(), parse("2026-12-21", "12:00"));
        assert!(m.tasks[0].snooze(friday + 540_000, 60));
        m.set_reminder(0, "", "", friday).unwrap();
        assert!(m.tasks[0].deadline().is_none());
    }
    #[test]
    fn recurring_skips_missed_days_and_weekends() {
        let friday = parse("2026-12-18", "12:00").unwrap();
        for (kind, date) in [(1, "2026-12-19"), (2, "2026-12-21"), (3, "2026-12-25")] {
            assert_eq!(next(friday, friday, kind), parse(date, "12:00"));
        }
    }
    #[test]
    fn calendar_roundtrips_and_invalid_dates_and_past_times_are_rejected() {
        let now = parse("2027-12-31", "12:30").unwrap();
        assert_eq!(draft(now, true).date, "2028-01-01");
        assert_eq!(draft(now, false).time, "12:30");
        assert!(parse("2028-02-29", "16:00").is_some());
        let mut memo = Memo::default();
        memo.add("test");
        for (date, time) in [
            ("2029-02-29", "16:00"),
            ("2028-04-31", "00:01"),
            ("2028-01-01", "24:00"),
            ("2028-01-01", "12:60"),
            ("2027-12-31", "12:30"),
            ("oops", "10"),
        ] {
            assert!(memo.set_reminder(0, date, time, now).is_err());
        }
    }

    #[test]
    fn overdue_tasks_survive_restart_fire_once_and_cancel_on_completion_or_removal() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("memos.json");
        let mut memo = Memo::default();
        for i in 0..4 {
            memo.add(&format!("task{i}"));
            memo.set_reminder(i, "2030-01-01", "09:00", 0).unwrap();
        }
        memo.tasks[1].done = true;
        memo.set_reminder(2, "", "", 0).unwrap();
        memo.tasks.pop();
        memo.save(&file).unwrap();
        let mut restored = Memo::load(&file).unwrap();
        let at = parse("2030-01-01", "09:00").unwrap();
        assert!(restored.due(at - 1).is_none());
        assert_eq!(restored.due(at).unwrap(), "Task reminder · task0");
        restored.save(&file).unwrap();
        assert!(Memo::load(&file).unwrap().due(at + 1).is_none());
    }
}
