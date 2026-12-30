//! Discount codes. A code takes an amount off some lines of an order.
use crate::money;
use crate::pricing::Line;

pub const CODES: [&str; 3] = ["SAVE10", "BULK5", "BOOKS2"];

pub fn is_known(code: &str) -> bool {
    CODES.contains(&code)
}

/// What `code` takes off one priced line (never more than the line total).
pub fn line_discount(code: &str, line: &Line) -> i64 {
    match code {
        // 10% off every line.
        "SAVE10" => money::percent_down(line.total, 10),
        // 5% off lines of 10 or more.
        "BULK5" if line.qty >= 10 => money::percent_down(line.total, 5),
        // 2.00 off each book.
        "BOOKS2" if line.category == "books" => (200 * line.qty).min(line.total),
        _ => 0,
    }
}
