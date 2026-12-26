//! Amounts are kept as whole cents.

/// `12`, `-3.5`, `0.25` as cents: at most 9 digits before the point, 1 or 2 after it.
pub fn parse(text: &str) -> Option<i64> {
    let (negative, body) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (whole, frac) = match body.split_once('.') {
        Some((w, f)) => (w, Some(f)),
        None => (body, None),
    };
    let all_digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !all_digits(whole) || whole.len() > 9 {
        return None;
    }
    let mut cents = whole.parse::<i64>().ok()? * 100;
    if let Some(f) = frac {
        if !all_digits(f) || f.len() > 2 {
            return None;
        }
        let value: i64 = f.parse().ok()?;
        cents += if f.len() == 1 { value * 10 } else { value };
    }
    Some(if negative { -cents } else { cents })
}

/// Cents as `-12.50`, `3.00`.
pub fn show(cents: i64) -> String {
    format!("{}.{:02}", cents / 100, (cents % 100).abs())
}
