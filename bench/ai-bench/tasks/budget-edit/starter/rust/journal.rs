//! The journal: one entry per line, `<date> <category> <amount>`.
use crate::money;

pub struct Entry {
    /// YYYY-MM-DD
    pub date: String,
    pub category: String,
    pub cents: i64,
}

/// The fields of a line: separated by runs of spaces and tabs.
fn fields(line: &str) -> Vec<&str> {
    line.split([' ', '\t']).filter(|f| !f.is_empty()).collect()
}

fn valid_date(text: &str) -> bool {
    let b = text.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(|c| c.is_ascii_digit());
    if !(digits(0..4) && digits(5..7) && digits(8..10)) {
        return false;
    }
    let month: u32 = text[5..7].parse().unwrap();
    let day: u32 = text[8..10].parse().unwrap();
    (1..=12).contains(&month) && (1..=31).contains(&day)
}

/// A lowercase ASCII letter, then lowercase letters, digits and `-`.
fn valid_category(text: &str) -> bool {
    let mut bytes = text.bytes();
    matches!(bytes.next(), Some(b'a'..=b'z'))
        && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn parse_line(number: usize, line: &str) -> Result<Entry, String> {
    let parts = fields(line);
    if parts.len() != 3 {
        return Err(format!("line {number}: expected date, category and amount"));
    }
    let (date, category, amount) = (parts[0], parts[1], parts[2]);
    if !valid_date(date) {
        return Err(format!("line {number}: bad date"));
    }
    if !valid_category(category) {
        return Err(format!("line {number}: bad category"));
    }
    let cents = money::parse(amount).ok_or_else(|| format!("line {number}: bad amount"))?;
    Ok(Entry { date: date.to_string(), category: category.to_string(), cents })
}

/// Every entry, in input order. Blank lines and `#` comments are skipped.
pub fn parse(text: &str) -> Result<Vec<Entry>, String> {
    let mut entries = Vec::new();
    for (i, raw) in text.split('\n').enumerate() {
        let line = raw.trim_matches([' ', '\t', '\r']);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        entries.push(parse_line(i + 1, line)?);
    }
    Ok(entries)
}
