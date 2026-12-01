//! Step conditions ("only run this step if …").

use chrono::{Datelike, Local, NaiveTime};

use crate::model::{Check, Condition};
use crate::vars::{expand, RunContext};

/// Evaluate a condition. Returns (result, human-readable explanation).
pub async fn evaluate(cond: &Condition, prev_ok: bool, ctx: &RunContext) -> (bool, String) {
    let (raw, what) = match &cond.check {
        Check::ProcessRunning { process } => {
            let name = process.clone();
            let running = tokio::task::spawn_blocking(move || crate::platform::processes::is_running(&name))
                .await
                .unwrap_or(false);
            (running, format!("{process} is running"))
        }
        Check::PathExists { path } => {
            let p = crate::platform::expand_env(&expand(path, ctx));
            (std::path::Path::new(&p).exists(), format!("{p} exists"))
        }
        Check::TimeBetween { start, end } => {
            let now = Local::now().time();
            (time_between(now, *start, *end), format!("time is between {} and {}", start.format("%H:%M"), end.format("%H:%M")))
        }
        Check::DayOfWeek { days } => {
            let today = crate::schedule::weekday_index(Local::now().weekday());
            (days.contains(&today), "today is a selected day".to_string())
        }
        Check::PreviousStepSucceeded => (prev_ok, "the previous step succeeded".to_string()),
    };
    let result = raw != cond.negate;
    let explanation = if cond.negate { format!("NOT ({what})") } else { what };
    (result, explanation)
}

/// Half-open window [start, end); windows that cross midnight wrap around.
pub fn time_between(now: NaiveTime, start: NaiveTime, end: NaiveTime) -> bool {
    if start <= end { now >= start && now < end } else { now >= start || now < end }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn t(s: &str) -> NaiveTime {
        NaiveTime::parse_from_str(s, "%H:%M").unwrap()
    }
    #[test]
    fn windows_wrap_midnight() {
        assert!(time_between(t("09:00"), t("08:00"), t("17:00")));
        assert!(!time_between(t("17:00"), t("08:00"), t("17:00")));
        assert!(time_between(t("23:30"), t("22:00"), t("06:00")));
        assert!(time_between(t("05:59"), t("22:00"), t("06:00")));
        assert!(!time_between(t("12:00"), t("22:00"), t("06:00")));
    }
}
