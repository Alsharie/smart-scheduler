//! Step conditions ("only run this step if …").

use chrono::{Datelike, Local, NaiveTime};

use crate::model::{Check, CompareOp, Condition};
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
            (
                time_between(now, *start, *end),
                format!("time is between {} and {}", start.format("%H:%M"), end.format("%H:%M")),
            )
        }
        Check::DayOfWeek { days } => {
            let today = crate::schedule::weekday_index(Local::now().weekday());
            (days.contains(&today), "today is a selected day".to_string())
        }
        Check::PreviousStepSucceeded => (prev_ok, "the previous step succeeded".to_string()),
        Check::ControlExists { window, control } => {
            let (w, c) = (crate::vars::expand_window(window, ctx), crate::vars::expand_control(control, ctx));
            let what = format!("the {} is on screen in {}", c.describe(), w.describe());
            let found = tokio::task::spawn_blocking(move || crate::platform::ui::control_exists(&w, &c)).await;
            (matches!(found, Ok(Ok(true))), what)
        }
        Check::Compare { left, op, right } => {
            let (l, r) = (expand(left, ctx), expand(right, ctx));
            (compare(&l, *op, &r), format!("\"{}\" {} \"{}\"", short(&l), op_text(*op), short(&r)))
        }
    };
    let result = raw != cond.negate;
    let explanation = if cond.negate { format!("NOT ({what})") } else { what };
    (result, explanation)
}

fn short(s: &str) -> String {
    let s = s.trim();
    if s.chars().count() > 60 {
        format!("{}…", s.chars().take(60).collect::<String>())
    } else {
        s.to_string()
    }
}

fn op_text(op: CompareOp) -> &'static str {
    match op {
        CompareOp::Equals => "equals",
        CompareOp::NotEquals => "does not equal",
        CompareOp::Contains => "contains",
        CompareOp::NotContains => "does not contain",
        CompareOp::GreaterThan => "is greater than",
        CompareOp::LessThan => "is less than",
        CompareOp::IsEmpty => "is empty",
        CompareOp::IsNotEmpty => "is not empty",
    }
}

/// Compare two expanded values. Numbers compare numerically; text comparisons
/// ignore surrounding whitespace, and `contains` ignores case.
pub fn compare(l: &str, op: CompareOp, r: &str) -> bool {
    let (l, r) = (l.trim(), r.trim());
    let nums = || Some((l.parse::<f64>().ok()?, r.parse::<f64>().ok()?));
    match op {
        CompareOp::Equals => nums().map(|(a, b)| a == b).unwrap_or(l == r),
        CompareOp::NotEquals => !nums().map(|(a, b)| a == b).unwrap_or(l == r),
        CompareOp::Contains => l.to_lowercase().contains(&r.to_lowercase()),
        CompareOp::NotContains => !l.to_lowercase().contains(&r.to_lowercase()),
        CompareOp::GreaterThan => nums().is_some_and(|(a, b)| a > b),
        CompareOp::LessThan => nums().is_some_and(|(a, b)| a < b),
        CompareOp::IsEmpty => l.is_empty(),
        CompareOp::IsNotEmpty => !l.is_empty(),
    }
}

/// Half-open window [start, end); windows that cross midnight wrap around.
pub fn time_between(now: NaiveTime, start: NaiveTime, end: NaiveTime) -> bool {
    if start <= end {
        now >= start && now < end
    } else {
        now >= start || now < end
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn t(s: &str) -> NaiveTime {
        NaiveTime::parse_from_str(s, "%H:%M").unwrap()
    }
    #[test]
    fn compare_values() {
        assert!(compare("200", CompareOp::Equals, "200.0"));
        assert!(compare(" ok ", CompareOp::Equals, "ok"));
        assert!(compare("Service Unavailable", CompareOp::Contains, "unavailable"));
        assert!(compare("15", CompareOp::GreaterThan, "9"));
        assert!(!compare("abc", CompareOp::GreaterThan, "1"));
        assert!(compare("", CompareOp::IsEmpty, ""));
        assert!(compare("404", CompareOp::NotEquals, "200"));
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
