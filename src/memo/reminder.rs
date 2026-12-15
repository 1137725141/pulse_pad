//! One-shot appointments use local calendar dates in the editor and Unix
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
        if unsafe { libc::mktime(&mut t) } < 0 {
            return ReminderDraft::default();
        }
    }
    ReminderDraft {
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
        "{:02}-{:02} {:02}:{:02}",
        t.tm_mon + 1,
        t.tm_mday,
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
    let secs = u64::try_from(unsafe { libc::mktime(&mut t) }).ok()?;
    ((t.tm_year, t.tm_mon, t.tm_mday, t.tm_hour, t.tm_min) == expected).then_some(secs * 1000)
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
            .ok_or("待办已完成或已移除")?;
        if date.is_empty() && time.is_empty() {
            task.remind_at = None;
        } else {
            let at = parse(date, time).ok_or("请输入有效日期和时间")?;
            if at <= now {
                return Err("请选择未来的时间");
            }
            task.remind_at = Some(at);
        }
        Ok(())
    }

    pub fn due(&mut self, now: u64) -> Option<String> {
        let mut count = 0;
        let mut first = String::new();
        for task in &mut self.tasks {
            if !task.done && task.remind_at.is_some_and(|at| at <= now) {
                task.remind_at = None;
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
            1 => Some(format!("待办提醒 · {first}")),
            _ => Some(format!("{count} 项待办到期 · {first}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
        assert_eq!(restored.due(at).unwrap(), "待办提醒 · task0");
        restored.save(&file).unwrap();
        assert!(Memo::load(&file).unwrap().due(at + 1).is_none());
    }
}
