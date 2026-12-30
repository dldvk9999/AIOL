//! Shipping: free for orders of only digital products and for goods of 50.00 or more.
use crate::pricing::Line;

const FEE: i64 = 499;
const FREE_FROM: i64 = 5000;

pub fn fee(lines: &[Line], goods_after_discount: i64) -> i64 {
    if lines.iter().all(|line| line.category == "digital") {
        return 0;
    }
    if goods_after_discount >= FREE_FROM {
        return 0;
    }
    FEE
}
