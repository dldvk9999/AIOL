//! Amounts of money, kept as whole cents.
use crate::text::whole;

/// Cents for `12.34` or `12` (1 to 6 digits, then optionally `.` and two digits).
pub fn parse(text: &str) -> Option<i64> {
    match text.split_once('.') {
        None => Some(whole(text, 6)? * 100),
        Some((units, cents)) => {
            let u = whole(units, 6)?;
            if cents.len() != 2 {
                return None;
            }
            Some(u * 100 + whole(cents, 2)?)
        }
    }
}

/// `12.34`, `-0.50`, `0.00`.
pub fn fmt(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let c = cents.abs();
    format!("{sign}{}.{:02}", c / 100, c % 100)
}

/// `pct` percent of a non-negative amount, rounded down to the cent.
pub fn percent_down(cents: i64, pct: i64) -> i64 {
    cents * pct / 100
}

/// `pct` percent of a non-negative amount, to the nearest cent (half a cent rounds up).
pub fn percent_round(cents: i64, pct: i64) -> i64 {
    (cents * pct + 50) / 100
}
