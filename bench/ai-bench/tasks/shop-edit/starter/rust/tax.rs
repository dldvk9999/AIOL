//! Sales tax, in percent of what the customer pays for a line, by product category.
use crate::money;

const RATES: [(&str, i64); 3] = [("food", 5), ("books", 0), ("digital", 0)];
const DEFAULT_RATE: i64 = 10;

pub fn rate(category: &str) -> i64 {
    RATES.iter().find(|(c, _)| *c == category).map(|(_, r)| *r).unwrap_or(DEFAULT_RATE)
}

pub fn tax(amount: i64, category: &str) -> i64 {
    money::percent_round(amount, rate(category))
}
