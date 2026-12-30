//! The orders file: lines `<order> <sku> <qty>` and `<order> code <code>`, grouped by order id.
use crate::catalog::{self, Product};
use crate::discounts;
use crate::errors::ShopError;
use crate::text::{content_lines, whole};

#[derive(Clone, Debug)]
pub struct Order {
    pub id: String,
    /// (sku, qty) in the order they first appear.
    pub items: Vec<(String, i64)>,
    pub code: Option<String>,
}

/// Orders in the order their ids first appear. Orders with no items are left out.
pub fn parse_orders(text: &str, catalog: &[Product]) -> Result<Vec<Order>, ShopError> {
    let mut orders: Vec<Order> = Vec::new();
    for (n, f) in content_lines(text) {
        if f.len() != 3 {
            return Err(ShopError::new(n, "expected <order> <sku> <qty> or <order> code <code>"));
        }
        let id = &f[0];
        let at = match orders.iter().position(|o| &o.id == id) {
            Some(at) => at,
            None => {
                orders.push(Order { id: id.clone(), items: Vec::new(), code: None });
                orders.len() - 1
            }
        };
        let order = &mut orders[at];
        if f[1] == "code" {
            if !discounts::is_known(&f[2]) {
                return Err(ShopError::new(n, format!("unknown code {}", f[2])));
            }
            if order.code.is_some() {
                return Err(ShopError::new(n, format!("order {id} already has a code")));
            }
            order.code = Some(f[2].clone());
            continue;
        }
        if catalog::find(catalog, &f[1]).is_none() {
            return Err(ShopError::new(n, format!("unknown sku {}", f[1])));
        }
        let qty = match whole(&f[2], 3) {
            Some(q) if q > 0 => q,
            _ => return Err(ShopError::new(n, format!("bad quantity {}", f[2]))),
        };
        match order.items.iter_mut().find(|(sku, _)| *sku == f[1]) {
            // The same product again: one line with the quantities added.
            Some(item) => item.1 += qty,
            None => order.items.push((f[1].clone(), qty)),
        }
    }
    Ok(orders.into_iter().filter(|o| !o.items.is_empty()).collect())
}
