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

use crate::model::{DayOff, IntervalUnit, Settings, TaskOptions, Trigger};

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

        Trigger::Daily { time, more_times } => {
            next_on_days(tz, local_after, after, times(time, more_times), 8, |_| true)
        }

        Trigger::Weekly { days, time, more_times, every, starts_on } => {
            let every = (*every).max(1) as i64;
            let sunday = |d: NaiveDate| d - Duration::days(weekday_index(d.weekday()) as i64);
            let on = |d: NaiveDate| {
                let weeks = starts_on.map_or(0, |s| (sunday(d) - sunday(s)).num_weeks());
                days.contains(&weekday_index(d.weekday())) && weeks >= 0 && weeks % every == 0
            };
            // A start date in the future is where the search begins.
            let ahead = starts_on.map_or(0, |s| (s - local_after.date()).num_days().max(0));
            next_on_days(tz, local_after, after, times(time, more_times), ahead + 7 * every + 8, on)
        }

        Trigger::MonthlyWeekday { week, weekday, time } => {
            let nth = |d: NaiveDate| match *week {
                -1 => d.month() != (d + Duration::days(7)).month(),
                n => (d.day() as i64 - 1) / 7 + 1 == n as i64,
            };
            let on = |d: NaiveDate| weekday_index(d.weekday()) == *weekday && nth(d);
            next_on_days(tz, local_after, after, vec![*time], 64, on)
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
    times: Vec<NaiveTime>,
    look_ahead: i64,
    on: impl Fn(NaiveDate) -> bool,
) -> Option<DateTime<Utc>> {
    let start = local_after.date();
    (0..=look_ahead)
        .map(|offset| start + Duration::days(offset))
        .filter(|date| on(*date))
        .find_map(|date| times.iter().filter_map(|t| resolve(tz, date.and_time(*t))).find(|t| *t > after))
}

fn times(first: &NaiveTime, more: &[NaiveTime]) -> Vec<NaiveTime> {
    let mut all: Vec<NaiveTime> = std::iter::once(first).chain(more).copied().collect();
    all.sort();
    all.dedup();
    all
}

/// The days on which a task doesn't run on its own.
#[derive(Debug, Clone, Default)]
pub struct Calendar {
    pub ends_on: Option<NaiveDate>,
    pub off: Vec<DayOff>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Blocked {
    Ended,
    /// The name of the day off, which may be empty.
    DayOff(String),
}

impl Calendar {
    pub fn of(options: &TaskOptions, settings: &Settings) -> Self {
        let mut off = options.skip_dates.clone();
        if options.skip_days_off {
            off.extend(settings.days_off.iter().cloned());
        }
        Self { ends_on: options.ends_on, off }
    }

    pub fn blocks(&self, day: NaiveDate) -> Option<Blocked> {
        if self.ends_on.is_some_and(|end| day > end) {
            return Some(Blocked::Ended);
        }
        self.off.iter().find(|d| d.covers(day)).map(|d| Blocked::DayOff(d.name.clone()))
    }

    pub fn blocks_today(&self) -> Option<Blocked> {
        self.blocks(Local::now().date_naive())
    }

    /// Earliest next run that isn't on a day off or after the end date.
    pub fn next_run(&self, triggers: &[Trigger], after: DateTime<Utc>) -> Option<DateTime<Utc>> {
        self.next_run_in(&Local, triggers, after)
    }

    pub fn next_run_in<Tz: TimeZone>(
        &self,
        tz: &Tz,
        triggers: &[Trigger],
        after: DateTime<Utc>,
    ) -> Option<DateTime<Utc>> {
        let mut cursor = after;
        // Each round moves on by at least a day; ten years of days off is plenty.
        for _ in 0..3660 {
            let t = triggers.iter().filter_map(|tr| next_after_in(tz, tr, cursor)).min()?;
            let day = t.with_timezone(tz).date_naive();
            match self.blocks(day) {
                None => return Some(t),
                Some(Blocked::Ended) => return None,
                Some(Blocked::DayOff(_)) => {
                    let tomorrow = resolve(tz, (day + Duration::days(1)).and_time(NaiveTime::MIN));
                    cursor = tomorrow.map_or(t, |m| (m - Duration::seconds(1)).max(t));
                }
            }
        }
        None
    }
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

/// Next `count` occurrences, used for the "upcoming runs" preview in the editor.
pub fn preview(calendar: &Calendar, triggers: &[Trigger], count: usize) -> Vec<DateTime<Utc>> {
    let mut out = Vec::with_capacity(count);
    let mut cursor = Utc::now();
    while out.len() < count {
        match calendar.next_run(triggers, cursor) {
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
        Trigger::Weekly { every, .. } if !(1..=52).contains(every) => Err("Repeat every 1 to 52 weeks".into()),
        Trigger::Weekly { every, starts_on: None, .. } if *every > 1 => {
            Err("Choose the week the schedule starts".into())
        }
        Trigger::Daily { more_times, .. } | Trigger::Weekly { more_times, .. } if more_times.len() > 48 => {
            Err("Use at most 48 times a day".into())
        }
        Trigger::MonthlyWeekday { week, weekday, .. } if !matches!(week, 1..=4 | -1) || *weekday > 6 => {
            Err("Choose the first to fourth or the last weekday of the month".into())
        }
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

    fn daily(times: &[NaiveTime]) -> Trigger {
        Trigger::Daily { time: times[0], more_times: times[1..].to_vec() }
    }

    fn weekly(days: Vec<u8>, time: &str, every: u32, starts_on: Option<NaiveDate>) -> Trigger {
        Trigger::Weekly { days, time: t(time), more_times: vec![], every, starts_on }
    }

    fn day(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    #[test]
    fn several_times_a_day() {
        let trig = daily(&[t("17:00"), t("09:00"), t("13:00")]);
        assert_eq!(next(&trig, "2026-05-01 08:00").as_deref(), Some("2026-05-01 09:00 Fri"));
        assert_eq!(next(&trig, "2026-05-01 09:00").as_deref(), Some("2026-05-01 13:00 Fri"));
        assert_eq!(next(&trig, "2026-05-01 17:00").as_deref(), Some("2026-05-02 09:00 Sat"));
    }

    #[test]
    fn every_second_week() {
        // The week of Sunday May 3; Mondays and Saturdays.
        let trig = weekly(vec![1, 6], "09:00", 2, Some(day("2026-05-06")));
        assert_eq!(next(&trig, "2026-04-01 00:00").as_deref(), Some("2026-05-04 09:00 Mon"));
        assert_eq!(next(&trig, "2026-05-04 09:00").as_deref(), Some("2026-05-09 09:00 Sat"));
        assert_eq!(next(&trig, "2026-05-09 09:00").as_deref(), Some("2026-05-18 09:00 Mon"));
        assert!(validate(&weekly(vec![1], "09:00", 2, None)).is_err());
    }

    #[test]
    fn weekday_of_the_month() {
        let first = Trigger::MonthlyWeekday { week: 1, weekday: 1, time: t("08:00") };
        assert_eq!(next(&first, "2026-05-01 00:00").as_deref(), Some("2026-05-04 08:00 Mon"));
        assert_eq!(next(&first, "2026-05-04 08:00").as_deref(), Some("2026-06-01 08:00 Mon"));
        let last = Trigger::MonthlyWeekday { week: -1, weekday: 4, time: t("08:00") };
        assert_eq!(next(&last, "2026-05-01 00:00").as_deref(), Some("2026-05-28 08:00 Thu"));
        assert!(validate(&Trigger::MonthlyWeekday { week: 5, weekday: 1, time: t("08:00") }).is_err());
    }

    #[test]
    fn days_off_and_end_date() {
        let off = |from: &str, to: &str, yearly| DayOff { name: "x".into(), from: day(from), to: day(to), yearly };
        let c = Calendar { ends_on: Some(day("2026-05-08")), off: vec![off("2026-05-02", "2026-05-05", false)] };
        let go = |c: &Calendar, tr: &Trigger, after: &str| {
            c.next_run_in(&tz(), std::slice::from_ref(tr), at(after))
                .map(|d| d.with_timezone(&tz()).format("%Y-%m-%d %H:%M").to_string())
        };
        let trig = daily(&[t("17:00")]);
        assert_eq!(go(&c, &trig, "2026-05-01 17:00").as_deref(), Some("2026-05-06 17:00"));
        assert_eq!(go(&c, &trig, "2026-05-08 17:00"), None);
        // Minute schedules jump over the whole day at once.
        let minutes = Trigger::Interval { every: 1, unit: IntervalUnit::Minutes, start_at: local("2026-05-01 00:00") };
        assert_eq!(go(&c, &minutes, "2026-05-01 23:59").as_deref(), Some("2026-05-06 00:00"));
        // Every year, across New Year.
        let y = off("2020-12-30", "2021-01-02", true);
        assert!(y.covers(day("2026-12-31")) && y.covers(day("2027-01-02")));
        assert!(!y.covers(day("2027-01-03")) && !y.covers(day("2026-12-29")));
        assert!(off("2024-02-29", "2024-02-29", true).covers(day("2026-03-01")));
    }

    #[test]
    fn once_only_in_future() {
        let trig = Trigger::Once { at: local("2026-05-01 08:00") };
        assert_eq!(next(&trig, "2026-04-30 09:00").as_deref(), Some("2026-05-01 08:00 Fri"));
        assert_eq!(next(&trig, "2026-05-01 08:00"), None);
    }

    #[test]
    fn daily_rolls_to_tomorrow() {
        let trig = daily(&[t("08:00")]);
        assert_eq!(next(&trig, "2026-05-01 07:59").as_deref(), Some("2026-05-01 08:00 Fri"));
        assert_eq!(next(&trig, "2026-05-01 08:00").as_deref(), Some("2026-05-02 08:00 Sat"));
    }

    #[test]
    fn weekly_selected_days() {
        // Mon(1), Wed(3)
        let trig = weekly(vec![1, 3], "09:30", 1, None);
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
        let triggers =
            [daily(&[t("18:00")]), daily(&[t("08:00")]), Trigger::ProcessStarted { process: "x.exe".into() }];
        let got = triggers.iter().filter_map(|tr| next_after_in(&tz(), tr, at("2026-05-01 09:00"))).min();
        assert_eq!(got, Some(at("2026-05-01 18:00")));
    }
}
