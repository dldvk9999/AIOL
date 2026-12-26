//! The reports: each returns the lines to print.
use crate::journal::Entry;
use crate::money;
use std::collections::BTreeMap;

/// The total of each category, by name, then the overall total.
pub fn balance(entries: &[Entry]) -> Vec<String> {
    if entries.is_empty() {
        return vec!["no entries".to_string()];
    }
    let mut totals: BTreeMap<&str, i64> = BTreeMap::new();
    for e in entries {
        *totals.entry(&e.category).or_insert(0) += e.cents;
    }
    let mut lines: Vec<String> = totals.iter().map(|(c, t)| format!("{c} {}", money::show(*t))).collect();
    lines.push(format!("total {}", money::show(entries.iter().map(|e| e.cents).sum())));
    lines
}

/// The total of each month (`YYYY-MM`), oldest first.
pub fn monthly(entries: &[Entry]) -> Vec<String> {
    if entries.is_empty() {
        return vec!["no entries".to_string()];
    }
    let mut totals: BTreeMap<&str, i64> = BTreeMap::new();
    for e in entries {
        *totals.entry(&e.date[..7]).or_insert(0) += e.cents;
    }
    totals.iter().map(|(m, t)| format!("{m} {}", money::show(*t))).collect()
}

/// The `count` biggest expenses (lowest amounts) among the negative ones, ties in input order.
pub fn top(entries: &[Entry], count: usize) -> Vec<String> {
    let mut spent: Vec<&Entry> = entries.iter().filter(|e| e.cents < 0).collect();
    if spent.is_empty() {
        return vec!["no expenses".to_string()];
    }
    spent.sort_by_key(|e| e.cents);
    spent.iter().take(count).map(|e| format!("{} {} {}", e.date, e.category, money::show(e.cents))).collect()
}
