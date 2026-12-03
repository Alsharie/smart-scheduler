//! Next-occurrence computation for time-based triggers.
//!
//! All schedules are defined in local wall-clock time; results are UTC instants.
//! Nonexistent local times (DST spring-forward gap) are skipped; ambiguous local
//! times (fall-back) resolve to the earliest instant so a job never runs twice.

use std::str::FromStr;

use chrono::{
    DateTime, Datelike, Duration, Local, LocalResult, Months, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc,
    Weekday,
};

use crate::model::{IntervalUnit, Trigger};

/// Resolve a local wall-clock time to an instant, generic over the zone so tests can pin a zone.
fn resolve<Tz: TimeZone>(tz: &Tz, naive: NaiveDateTime) -> Option<DateTime<Utc>> {
    match tz.from_local_datetime(&naive) {
        LocalResult::Single(dt) => Some(dt.with_timezone(&Utc)),
        LocalResult::Ambiguous(a, b) => Some(a.min(b).with_timezone(&Utc)),
        LocalResult::None => None,
    }
}

pub fn weekday_index(w: Weekday) -> u8 {
    w.num_days_from_sunday() as u8
}

fn last_day_of_month(year: i32, month: u32) -> u32 {
    let first = NaiveDate::from_ymd_opt(year, month, 1).expect("valid month");
    let next = first + Months::new(1);
    (next - Duration::days(1)).day()
}

/// Next time strictly after `after` that the trigger fires, or `None` for event
/// triggers / exhausted one-shot schedules / invalid configs.
pub fn next_after(trigger: &Trigger, after: DateTime<Utc>) -> Option<DateTime<Utc>> {
    next_after_in(&Local, trigger, after)
}

pub fn next_after_in<Tz: TimeZone>(tz: &Tz, trigger: &Trigger, after: DateTime<Utc>) -> Option<DateTime<Utc>> {
    let local_after = after.with_timezone(tz).naive_local();
    match trigger {
        Trigger::Once { at } => resolve(tz, *at).filter(|t| *t > after),

        Trigger::Interval { every, unit, start_at } => {
            if *every == 0 {
                return None;
            }
            let step = match unit {
                IntervalUnit::Minutes => Duration::minutes(*every as i64),
                IntervalUnit::Hours => Duration::hours(*every as i64),
                IntervalUnit::Days => Duration::days(*every as i64),
            };
            // Minute/hour intervals are elapsed-time based (anchored on the UTC instant);
            // day intervals keep the local wall-clock time across DST changes.
            match unit {
                IntervalUnit::Days => {
                    let mut candidate = *start_at;
                    if candidate <= local_after {
                        let behind = (local_after - candidate).num_days() / (*every as i64);
                        candidate += Duration::days(behind * *every as i64);
                    }
                    for _ in 0..1000 {
                        if let Some(t) = resolve(tz, candidate) {
                            if t > after {
                                return Some(t);
                            }
                        }
                        candidate += step;
                    }
                    None
                }
                _ => {
                    let anchor = resolve(tz, *start_at).or_else(|| resolve(tz, *start_at + Duration::hours(1)))?;
                    if anchor > after {
                        return Some(anchor);
                    }
                    let elapsed = (after - anchor).num_seconds();
                    let n = elapsed / step.num_seconds() + 1;
                    Some(anchor + Duration::seconds(n * step.num_seconds()))
                }
            }
        }

        Trigger::Daily { time } => next_on_days(tz, local_after, after, *time, &[0, 1, 2, 3, 4, 5, 6]),

        Trigger::Weekly { days, time } => {
            if days.is_empty() {
                return None;
            }
            next_on_days(tz, local_after, after, *time, days)
        }

        Trigger::Monthly { day, time } => {
            if *day == 0 || *day > 31 || *day < -1 {
                return None;
            }
            let mut year = local_after.year();
            let mut month = local_after.month();
            for _ in 0..24 {
                let last = last_day_of_month(year, month);
                let d = if *day == -1 { last } else { (*day as u32).min(last) };
                let date = NaiveDate::from_ymd_opt(year, month, d)?;
                if let Some(t) = resolve(tz, date.and_time(*time)) {
                    if t > after {
                        return Some(t);
                    }
                }
                month += 1;
                if month > 12 {
                    month = 1;
                    year += 1;
                }
            }
            None
        }

        Trigger::Yearly { month, day, time } => {
            if !(1..=12).contains(month) || !(1..=31).contains(day) {
                return None;
            }
            for year in local_after.year()..local_after.year() + 9 {
                // Feb 29 falls back to Feb 28 on non-leap years.
                let d = (*day as u32).min(last_day_of_month(year, *month as u32));
                let date = NaiveDate::from_ymd_opt(year, *month as u32, d)?;
                if let Some(t) = resolve(tz, date.and_time(*time)) {
                    if t > after {
                        return Some(t);
                    }
                }
            }
            None
        }

        Trigger::Cron { expression } => {
            let schedule = parse_cron(expression).ok()?;
            schedule.after(&after.with_timezone(tz)).next().map(|t| t.with_timezone(&Utc))
        }

        _ => None,
    }
}

fn next_on_days<Tz: TimeZone>(
    tz: &Tz,
    local_after: NaiveDateTime,
    after: DateTime<Utc>,
    time: NaiveTime,
    days: &[u8],
) -> Option<DateTime<Utc>> {
    let start = local_after.date();
    for offset in 0..=8 {
        let date = start + Duration::days(offset);
        if !days.contains(&weekday_index(date.weekday())) {
            continue;
        }
        if let Some(t) = resolve(tz, date.and_time(time)) {
            if t > after {
                return Some(t);
            }
        }
    }
    None
}

/// Parse a 5-field cron expression (`min hour dom mon dow`); 6/7-field
/// expressions (with seconds/year) are accepted as-is.
pub fn parse_cron(expression: &str) -> Result<cron::Schedule, String> {
    let fields: Vec<&str> = expression.split_whitespace().collect();
    let normalized = match fields.len() {
        5 => {
            // Standard cron uses 0/7 = Sunday; the `cron` crate uses 1 = Sunday.
            // Convert numeric day-of-week values to names to avoid ambiguity.
            let dow = convert_dow(fields[4])?;
            format!("0 {} {} {} {} {}", fields[0], fields[1], fields[2], fields[3], dow)
        }
        6 | 7 => expression.to_string(),
        _ => return Err("Cron expressions need 5 fields: minute hour day month weekday".into()),
    };
    cron::Schedule::from_str(&normalized).map_err(|e| format!("Invalid cron expression: {e}"))
}

fn convert_dow(field: &str) -> Result<String, String> {
    const NAMES: [&str; 8] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    let mut out = String::new();
    let mut num = String::new();
    let flush = |num: &mut String, out: &mut String| -> Result<(), String> {
        if !num.is_empty() {
            let n: usize = num.parse().map_err(|_| "bad weekday".to_string())?;
            if n > 7 {
                return Err("Weekday must be 0-7".into());
            }
            out.push_str(NAMES[n]);
            num.clear();
        }
        Ok(())
    };
    let mut after_slash = false;
    for ch in field.chars() {
        if ch.is_ascii_digit() && !after_slash {
            num.push(ch);
        } else {
            flush(&mut num, &mut out)?;
            after_slash = ch == '/' || (after_slash && ch.is_ascii_digit());
            out.push(ch);
        }
    }
    flush(&mut num, &mut out)?;
    Ok(out)
}

/// Earliest next run across all time-based triggers of a task.
pub fn next_run(triggers: &[Trigger], after: DateTime<Utc>) -> Option<DateTime<Utc>> {
    triggers.iter().filter_map(|t| next_after(t, after)).min()
}

/// Next `count` occurrences, used for the "upcoming runs" preview in the editor.
pub fn preview(triggers: &[Trigger], count: usize) -> Vec<DateTime<Utc>> {
    let mut out = Vec::with_capacity(count);
    let mut cursor = Utc::now();
    while out.len() < count {
        match next_run(triggers, cursor) {
            Some(t) => {
                out.push(t);
                cursor = t;
            }
            None => break,
        }
    }
    out
}

/// Validate trigger configuration; returns a user-facing message on error.
pub fn validate(trigger: &Trigger) -> Result<(), String> {
    match trigger {
        Trigger::Interval { every, .. } if *every == 0 => Err("Interval must be at least 1".into()),
        Trigger::Weekly { days, .. } if days.is_empty() => Err("Pick at least one day of the week".into()),
        Trigger::Weekly { days, .. } if days.iter().any(|d| *d > 6) => Err("Invalid day of week".into()),
        Trigger::Monthly { day, .. } if *day == 0 || *day > 31 || *day < -1 => {
            Err("Day of month must be 1-31 or last".into())
        }
        Trigger::Yearly { month, day, .. } if !(1..=12).contains(month) || !(1..=31).contains(day) => {
            Err("Invalid month/day".into())
        }
        Trigger::Cron { expression } => parse_cron(expression).map(|_| ()),
        Trigger::ProcessStarted { process } | Trigger::ProcessStopped { process } if process.trim().is_empty() => {
            Err("Enter a process name".into())
        }
        Trigger::FileChanged { path, .. } if path.trim().is_empty() => Err("Choose a folder to watch".into()),
        Trigger::FileChanged { pattern, .. } if !pattern.is_empty() && glob::Pattern::new(pattern).is_err() => {
            Err("Invalid file pattern".into())
        }
        Trigger::SystemCondition { threshold, .. } if !threshold.is_finite() || *threshold < 0.0 => {
            Err("Threshold must be a positive number".into())
        }
        Trigger::Hotkey { accelerator } if !crate::safety::valid_accelerator(accelerator) => {
            Err("Shortcuts need at least one modifier and a key, e.g. Ctrl+Alt+K".into())
        }
        Trigger::Power { event: crate::model::PowerEvent::BatteryBelow, threshold }
            if *threshold == 0 || *threshold >= 100 =>
        {
            Err("Battery level must be between 1 and 99%".into())
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    fn tz() -> FixedOffset {
        FixedOffset::east_opt(3 * 3600).unwrap() // UTC+3
    }
    fn local(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }
    fn at(s: &str) -> DateTime<Utc> {
        resolve(&tz(), local(s)).unwrap()
    }
    fn t(s: &str) -> NaiveTime {
        NaiveTime::parse_from_str(s, "%H:%M").unwrap()
    }
    fn next(trigger: &Trigger, after: &str) -> Option<String> {
        next_after_in(&tz(), trigger, at(after)).map(|d| d.with_timezone(&tz()).format("%Y-%m-%d %H:%M %a").to_string())
    }

    #[test]
    fn once_only_in_future() {
        let trig = Trigger::Once { at: local("2026-05-01 08:00") };
        assert_eq!(next(&trig, "2026-04-30 09:00").as_deref(), Some("2026-05-01 08:00 Fri"));
        assert_eq!(next(&trig, "2026-05-01 08:00"), None);
    }

    #[test]
    fn daily_rolls_to_tomorrow() {
        let trig = Trigger::Daily { time: t("08:00") };
        assert_eq!(next(&trig, "2026-05-01 07:59").as_deref(), Some("2026-05-01 08:00 Fri"));
        assert_eq!(next(&trig, "2026-05-01 08:00").as_deref(), Some("2026-05-02 08:00 Sat"));
    }

    #[test]
    fn weekly_selected_days() {
        // Mon(1), Wed(3)
        let trig = Trigger::Weekly { days: vec![1, 3], time: t("09:30") };
        assert_eq!(next(&trig, "2026-05-01 10:00").as_deref(), Some("2026-05-04 09:30 Mon"));
        assert_eq!(next(&trig, "2026-05-04 09:30").as_deref(), Some("2026-05-06 09:30 Wed"));
    }

    #[test]
    fn monthly_clamps_and_last_day() {
        let trig = Trigger::Monthly { day: 31, time: t("12:00") };
        assert_eq!(next(&trig, "2026-02-01 00:00").as_deref(), Some("2026-02-28 12:00 Sat"));
        let last = Trigger::Monthly { day: -1, time: t("12:00") };
        assert_eq!(next(&last, "2026-04-30 12:00").as_deref(), Some("2026-05-31 12:00 Sun"));
    }

    #[test]
    fn yearly_leap_day_falls_back() {
        let trig = Trigger::Yearly { month: 2, day: 29, time: t("10:00") };
        assert_eq!(next(&trig, "2026-03-01 00:00").as_deref(), Some("2027-02-28 10:00 Sun"));
        assert_eq!(next(&trig, "2027-03-01 00:00").as_deref(), Some("2028-02-29 10:00 Tue"));
    }

    #[test]
    fn interval_minutes_aligned_to_anchor() {
        let trig = Trigger::Interval { every: 15, unit: IntervalUnit::Minutes, start_at: local("2026-05-01 08:05") };
        assert_eq!(next(&trig, "2026-05-01 07:00").as_deref(), Some("2026-05-01 08:05 Fri"));
        assert_eq!(next(&trig, "2026-05-01 08:05").as_deref(), Some("2026-05-01 08:20 Fri"));
        assert_eq!(next(&trig, "2026-05-01 09:00").as_deref(), Some("2026-05-01 09:05 Fri"));
    }

    #[test]
    fn interval_days() {
        let trig = Trigger::Interval { every: 3, unit: IntervalUnit::Days, start_at: local("2026-05-01 06:00") };
        assert_eq!(next(&trig, "2026-05-02 00:00").as_deref(), Some("2026-05-04 06:00 Mon"));
        assert_eq!(next(&trig, "2026-05-04 06:00").as_deref(), Some("2026-05-07 06:00 Thu"));
    }

    #[test]
    fn cron_five_fields_with_standard_weekdays() {
        // 08:30 on Mondays (standard cron: 1 = Monday)
        let trig = Trigger::Cron { expression: "30 8 * * 1".into() };
        assert_eq!(next(&trig, "2026-05-01 00:00").as_deref(), Some("2026-05-04 08:30 Mon"));
        // 0 and 7 are both Sunday; ranges work too.
        let sun = Trigger::Cron { expression: "0 9 * * 0".into() };
        assert_eq!(next(&sun, "2026-05-01 00:00").as_deref(), Some("2026-05-03 09:00 Sun"));
        let weekdays = Trigger::Cron { expression: "0 9 * * 1-5".into() };
        assert_eq!(next(&weekdays, "2026-05-01 10:00").as_deref(), Some("2026-05-04 09:00 Mon"));
        let every15 = Trigger::Cron { expression: "*/15 * * * *".into() };
        assert_eq!(next(&every15, "2026-05-01 10:01").as_deref(), Some("2026-05-01 10:15 Fri"));
    }

    #[test]
    fn invalid_cron_rejected() {
        assert!(validate(&Trigger::Cron { expression: "nonsense".into() }).is_err());
        assert!(validate(&Trigger::Cron { expression: "0 9 * * 9".into() }).is_err());
    }

    #[test]
    fn next_run_takes_earliest_trigger() {
        let triggers = [
            Trigger::Daily { time: t("18:00") },
            Trigger::Daily { time: t("08:00") },
            Trigger::ProcessStarted { process: "x.exe".into() },
        ];
        let got = triggers.iter().filter_map(|tr| next_after_in(&tz(), tr, at("2026-05-01 09:00"))).min();
        assert_eq!(got, Some(at("2026-05-01 18:00")));
    }
}
