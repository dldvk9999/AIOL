//! What an order costs: its lines, discount, tax and shipping.
use crate::catalog::{self, Product};
use crate::discounts;
use crate::orders::Order;
use crate::shipping;
use crate::tax;

#[derive(Clone, Debug)]
pub struct Line {
    pub sku: String,
    pub name: String,
    pub category: String,
    pub qty: i64,
    pub unit: i64,
    pub total: i64,
    pub discount: i64,
    pub tax: i64,
}

#[derive(Clone, Debug)]
pub struct Priced {
    pub id: String,
    pub code: Option<String>,
    pub lines: Vec<Line>,
    pub goods: i64,
    pub discount: i64,
    pub tax: i64,
    pub shipping: i64,
    pub total: i64,
}

pub fn price(order: &Order, catalog: &[Product]) -> Priced {
    let mut lines = Vec::new();
    for (sku, qty) in &order.items {
        let p = catalog::find(catalog, sku).expect("orders only name known products");
        let mut line = Line {
            sku: sku.clone(),
            name: p.name.clone(),
            category: p.category.clone(),
            qty: *qty,
            unit: p.price,
            total: p.price * qty,
            discount: 0,
            tax: 0,
        };
        if let Some(code) = &order.code {
            line.discount = discounts::line_discount(code, &line);
        }
        // Tax is charged on what is left of the line after its discount.
        line.tax = tax::tax(line.total - line.discount, &line.category);
        lines.push(line);
    }
    let goods: i64 = lines.iter().map(|l| l.total).sum();
    let discount: i64 = lines.iter().map(|l| l.discount).sum();
    let taxes: i64 = lines.iter().map(|l| l.tax).sum();
    let ship = shipping::fee(&lines, goods - discount);
    Priced {
        id: order.id.clone(),
        code: order.code.clone(),
        lines,
        goods,
        discount,
        tax: taxes,
        shipping: ship,
        total: goods - discount + taxes + ship,
    }
}
