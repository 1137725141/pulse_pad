//! Decimal GB budgets, evaluated in the monitored machine's calendar.
//! A custom renewal date uses only measured days, never a scaled projection.
use crate::i18n::tr;
use crate::{
    collectors::traffic::{self, Bytes, Daily, Totals},
    Budget,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Direction {
    #[default]
    Both,
    Upload,
    Download,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Quota {
    gb: u32,
    #[serde(default = "first")]
    reset_day: u8,
    #[serde(default)]
    direction: Direction,
}

fn first() -> u8 {
    1
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Usage {
    pub start: u32,
    pub used: u64,
    pub tier: u8,
    pub projected: Option<u64>,
    pct: f64,
    days_left: u32,
    partial: bool,
    legacy: bool,
}

fn length(month: u32) -> u32 {
    let year = month / 100;
    match month % 100 {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    }
}

fn previous(month: u32) -> u32 {
    if month % 100 == 1 {
        month - 89
    } else {
        month - 1
    }
}

fn next(month: u32) -> u32 {
    if month % 100 == 12 {
        month + 89
    } else {
        month + 1
    }
}

pub(super) fn valid_days(days: &[Daily]) -> bool {
    if days.len() > 31 {
        return false;
    }
    let mut expected = None;
    for d in days {
        let (m, day) = (d.date / 100, d.date % 100);
        if !(197001..=999912).contains(&m)
            || !(1..=length(m)).contains(&day)
            || expected.is_some_and(|date| date != d.date)
        {
            return false;
        }
        expected = Some(if day == 1 {
            let p = previous(m);
            p * 100 + length(p)
        } else {
            d.date - 1
        });
    }
    true
}

impl Quota {
    pub(super) fn parse(gb: &str, day: &str, direction: i32) -> Result<Option<Self>, &'static str> {
        let gb = gb
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|n| *n <= 1_000_000)
            .ok_or("quota.invalid")?;
        if gb == 0 {
            return Ok(None);
        }
        let reset_day = day
            .trim()
            .parse::<u8>()
            .ok()
            .filter(|n| (1..=31).contains(n))
            .ok_or("quota.day_range")?;
        let direction = match direction {
            0 => Direction::Both,
            1 => Direction::Upload,
            2 => Direction::Download,
            _ => return Err("quota.direction"),
        };
        Ok(Some(Self {
            gb,
            reset_day,
            direction,
        }))
    }

    pub(super) fn limit(self) -> u64 {
        u64::from(self.gb) * 1_000_000_000
    }

    pub(super) fn usage(
        self,
        traffic: Option<Totals>,
        days: &[Daily],
        sampled: u64,
    ) -> Option<Usage> {
        if !(1..=1_000_000).contains(&self.gb)
            || !(1..=31).contains(&self.reset_day)
            || !valid_days(days)
        {
            return None;
        }
        let totals = traffic?;
        let today = match days.first() {
            Some(day) => day.date,
            None if self.reset_day == 1 => traffic::date(sampled)?,
            None => return None,
        };
        let (month, day) = (today / 100, today % 100);
        let reset = |m| u32::from(self.reset_day).min(length(m));
        let (start, days_left, count) = if day >= reset(month) {
            (
                month * 100 + reset(month),
                length(month) - day + reset(next(month)),
                day - reset(month) + 1,
            )
        } else {
            let p = previous(month);
            (
                p * 100 + reset(p),
                reset(month) - day,
                length(p) - reset(p) + 1 + day,
            )
        };
        let mut partial = false;
        let total = if self.reset_day == 1 {
            totals.month
        } else {
            let mut sum = Bytes::default();
            let mut n = 0;
            for b in days.iter().take(count as usize).filter_map(|day| day.bytes) {
                sum.add(b);
                n += 1;
            }
            if n == 0 {
                return None;
            }
            partial = n < count;
            sum
        };
        let billed = |total: Bytes| match self.direction {
            Direction::Both => total.up.saturating_add(total.down),
            Direction::Upload => total.up,
            Direction::Download => total.down,
        };
        let used = billed(total);
        // Never extrapolate a partial custom bill, a missing day or today's
        // incomplete upload. Use the last 3–7 consecutive completed days.
        let past = (count - 1).min(7) as usize;
        let projected = (|| {
            if partial || past < 3 {
                return None;
            }
            let today = billed(days.first()?.bytes?);
            let mut sum = 0u128;
            for day in days.get(1..=past)? {
                sum += u128::from(billed(day.bytes?));
            }
            let mean = (sum / past as u128) as u64;
            Some(
                used.saturating_add(mean.saturating_sub(today))
                    .saturating_add(mean.saturating_mul(u64::from(days_left - 1))),
            )
        })();
        let pct = used as f64 * 100. / self.limit() as f64;
        let tier = if pct >= 95. {
            95
        } else if pct >= 80. {
            80
        } else {
            0
        };
        Some(Usage {
            start,
            used,
            tier,
            projected,
            pct,
            days_left,
            partial,
            legacy: days.is_empty(),
        })
    }

    pub(super) fn card(self, usage: Option<Usage>, legacy: bool) -> Budget {
        let mut card = Budget {
            gb: self.gb.min(i32::MAX as u32) as i32,
            reset: i32::from(self.reset_day),
            direction: self.direction as i32,
            ..Default::default()
        };
        if let Some(u) = usage {
            card.fraction = (u.pct / 100.).min(1.) as f32;
            card.level = if u.tier == 95 {
                2
            } else {
                i32::from(u.tier == 80)
            };
            let direction =
                [tr("quota.total"), tr("quota.up"), tr("quota.down")][card.direction as usize];
            let prefix = if u.partial { "≥ " } else { "" };
            card.label = format!(
                "{direction}  {prefix}{} / {} GB",
                traffic::amount(u.used),
                self.gb
            )
            .into();
            card.percent = format!("{}%", u.pct.floor() as u64).into();
            let remaining = self.limit().abs_diff(u.used);
            if !u.partial && !u.legacy {
                let per_day =
                    traffic::amount(self.limit().saturating_sub(u.used) / u64::from(u.days_left));
                card.forecast = match u.projected {
                    Some(bytes) => {
                        let over = bytes > self.limit();
                        card.over = over;
                        msg!(
                            "quota.estimate",
                            state = if over {
                                tr("quota.forecast_over")
                            } else {
                                tr("quota.forecast_total")
                            },
                            amount =
                                traffic::amount(if over { bytes - self.limit() } else { bytes }),
                            per_day = per_day
                        )
                    }
                    None => msg!("quota.wait", per_day = per_day),
                }
                .into();
            }
            let state = if u.used > self.limit() {
                tr("quota.over")
            } else {
                tr("quota.left")
            };
            card.note = if u.partial {
                msg!("quota.partial", days = u.days_left)
            } else if u.legacy {
                msg!(
                    "quota.month_start",
                    state = state,
                    amount = traffic::amount(remaining)
                )
            } else {
                msg!(
                    "quota.renews",
                    state = state,
                    amount = traffic::amount(remaining),
                    days = u.days_left
                )
            }
            .into();
        } else {
            card.label = msg!("quota.monthly", amount = self.gb).into();
            card.note = if legacy && self.reset_day != 1 {
                tr("quota.need_daily")
            } else {
                tr("quota.wait_data")
            }
            .into();
        }
        card
    }

    pub(super) fn gb(self) -> u32 {
        self.gb
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn day(date: u32, gb: u64) -> Daily {
        Daily {
            date,
            bytes: Some(Bytes {
                up: gb * 1_000_000_000,
                down: gb * 2_000_000_000,
            }),
        }
    }
    #[test]
    fn directions_and_legacy_totals_use_decimal_gb() {
        let t = Some(Totals {
            month: Bytes {
                up: 800_000_000,
                down: 150_000_000,
            },
            ..Default::default()
        });
        for (direction, level, used) in [
            (0, 95, 950_000_000),
            (1, 80, 800_000_000),
            (2, 0, 150_000_000),
        ] {
            let q = Quota::parse("1", "1", direction).unwrap().unwrap();
            let u = q.usage(t, &[], 1_800_000_000).unwrap();
            assert_eq!((u.tier, u.used), (level, used));
            assert!(u.legacy);
        }
        let q = Quota::parse("1", "9", 0).unwrap().unwrap();
        assert!(q.usage(t, &[], 1_800_000_000).is_none());
        assert!(Quota::parse("0", "", 0).unwrap().is_none());
        for (gb, d, how) in [
            ("-1", "1", 0),
            ("1", "0", 1),
            ("1", "32", 0),
            ("NaN", "1", 0),
            ("1", "1", 3),
        ] {
            assert!(Quota::parse(gb, d, how).is_err());
        }
    }

    #[test]
    fn projection_excludes_partial_today_and_missing_days_uses_server_direction() {
        let q = Quota::parse("100", "2", 1).unwrap().unwrap();
        let mut history = [
            day(20260405, 2),
            day(20260404, 3),
            day(20260403, 4),
            day(20260402, 5),
        ];
        let usage = |d: &[Daily]| q.usage(Some(Totals::default()), d, 0).unwrap();
        let u = usage(&history);
        assert_eq!(u.used, 14_000_000_000);
        assert_eq!(u.projected, Some(120_000_000_000));
        let card = q.card(Some(u), false);
        assert!(card.over && card.forecast.contains("/day"));
        history[1].bytes = None;
        assert_eq!(usage(&history).projected, None);
        assert!(q.card(Some(usage(&history)), false).forecast.is_empty());
        assert_eq!(usage(&history[2..]).projected, None);
    }

    #[test]
    fn renewal_is_in_server_calendar_even_for_leap_and_short_months() {
        let q = Quota::parse("100", "31", 1).unwrap().unwrap();
        let t = Some(Totals::default());
        let complete = [day(20240301, 8), day(20240229, 20), day(20240228, 90)];
        let u = q.usage(t, &complete, 0).unwrap();
        assert_eq!(
            (u.start, u.days_left, u.used, u.partial),
            (20240229, 30, 28_000_000_000, false)
        );
        let u = q.usage(t, &[day(20250228, 15)], 0).unwrap();
        assert_eq!(
            (u.start, u.days_left, u.used),
            (20250228, 31, 15_000_000_000)
        );
        let u = q.usage(t, &[day(20260102, 30)], 0).unwrap();
        assert!(u.partial);
        assert_eq!(u.start, 20251231);
        assert_eq!(length(210002), 28);
        assert_eq!(length(200002), 29);
        assert!(valid_days(&[day(20260101, 2), day(20251231, 2)]));
        assert!(!valid_days(&[day(20260301, 1), day(20260229, 2)]));
        assert!(!valid_days(&[day(20260111, 0); 2]));
        assert!(!valid_days(&[day(20260001, 0)]));
        assert!(!valid_days(&[day(20261212, 0); 32]));
    }
}
