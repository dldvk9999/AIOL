//! Stock: orders are taken in file order while there is enough of every item.
use crate::catalog::Product;
use crate::orders::Order;

/// An order and, when it was rejected, the first item there was not enough of.
pub type CheckResult = (Order, Option<String>);

/// The results, and the stock left after the accepted orders (sku, count) in catalog order.
/// An order is rejected, as a whole, when an item needs more than is left. A rejected order takes
/// nothing from the stock.
pub fn check(orders: &[Order], catalog: &[Product]) -> (Vec<CheckResult>, Vec<(String, i64)>) {
    let mut left: Vec<(String, i64)> = catalog.iter().map(|p| (p.sku.clone(), p.stock)).collect();
    let mut results = Vec::new();
    for order in orders {
        let count = |left: &Vec<(String, i64)>, sku: &str| left.iter().find(|(s, _)| s == sku).map(|(_, n)| *n).unwrap_or(0);
        let short = order.items.iter().find(|(sku, qty)| *qty > count(&left, sku)).map(|(sku, _)| sku.clone());
        if short.is_none() {
            for (sku, qty) in &order.items {
                if let Some(entry) = left.iter_mut().find(|(s, _)| s == sku) {
                    entry.1 -= qty;
                }
            }
        }
        results.push((order.clone(), short));
    }
    (results, left)
}
