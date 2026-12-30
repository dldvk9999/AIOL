//! The three reports: invoice, stock and sales. Each returns its output lines.
use crate::catalog::Product;
use crate::inventory::CheckResult;
use crate::money;
use crate::orders::Order;
use crate::pricing;

pub fn invoice(results: &[CheckResult], catalog: &[Product]) -> Vec<String> {
    let mut out = Vec::new();
    for (order, short) in results {
        if let Some(sku) = short {
            out.push(format!("order {} rejected: not enough {sku}", order.id));
            continue;
        }
        let p = pricing::price(order, catalog);
        out.push(format!("order {}", p.id));
        for line in &p.lines {
            out.push(format!("  {} x {} ({}) {} = {}", line.qty, line.name, line.sku, money::fmt(line.unit), money::fmt(line.total)));
        }
        out.push(format!("  goods {}", money::fmt(p.goods)));
        if let Some(code) = &p.code {
            out.push(format!("  discount {code} {}", money::fmt(-p.discount)));
        }
        out.push(format!("  tax {}", money::fmt(p.tax)));
        out.push(format!("  shipping {}", money::fmt(p.shipping)));
        out.push(format!("  total {}", money::fmt(p.total)));
    }
    out
}

/// What is left of each product after the accepted orders, in catalog order.
pub fn stock(orders: &[Order], catalog: &[Product]) -> Vec<String> {
    let mut left: Vec<(String, i64)> = catalog.iter().map(|p| (p.sku.clone(), p.stock)).collect();
    for order in orders {
        for (sku, qty) in &order.items {
            if let Some(entry) = left.iter_mut().find(|(s, _)| s == sku) {
                entry.1 -= qty;
            }
        }
    }
    left.iter().map(|(sku, n)| format!("{sku} {n}{}", if *n == 0 { " (sold out)" } else { "" })).collect()
}

/// Units and amount (after discounts, before tax) per category, then the accepted orders' total.
pub fn sales(results: &[CheckResult], catalog: &[Product]) -> Vec<String> {
    // (category, units, amount) in the order categories first come up.
    let mut per: Vec<(String, i64, i64)> = Vec::new();
    let (mut count, mut grand) = (0, 0);
    for (order, short) in results {
        if short.is_some() {
            continue;
        }
        let p = pricing::price(order, catalog);
        count += 1;
        grand += p.total;
        for line in &p.lines {
            match per.iter_mut().find(|(c, _, _)| *c == line.category) {
                Some(entry) => {
                    entry.1 += line.qty;
                    entry.2 += line.total - line.discount;
                }
                None => per.push((line.category.clone(), line.qty, line.total - line.discount)),
            }
        }
    }
    let mut out = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    for product in catalog {
        if seen.contains(&product.category.as_str()) {
            continue;
        }
        if let Some((cat, units, amount)) = per.iter().find(|(c, _, _)| *c == product.category) {
            seen.push(&product.category);
            out.push(format!("{cat} {units} units {}", money::fmt(*amount)));
        }
    }
    out.push(format!("total {count} orders {}", money::fmt(grand)));
    out
}
