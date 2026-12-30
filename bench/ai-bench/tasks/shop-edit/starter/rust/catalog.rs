//! The catalog file: one product per line, `<sku> <category> <price> <stock> <name>`.
use crate::errors::ShopError;
use crate::money;
use crate::text::{content_lines, whole};

#[derive(Clone, Debug)]
pub struct Product {
    pub sku: String,
    pub category: String,
    /// Cents.
    pub price: i64,
    pub stock: i64,
    pub name: String,
}

/// Products in file order (look one up with `find`). The name is the rest of the line, joined
/// by single spaces.
pub fn parse_catalog(text: &str) -> Result<Vec<Product>, ShopError> {
    let mut products: Vec<Product> = Vec::new();
    for (n, f) in content_lines(text) {
        if f.len() < 5 {
            return Err(ShopError::new(n, "expected <sku> <category> <price> <stock> <name>"));
        }
        let price = money::parse(&f[2]).ok_or_else(|| ShopError::new(n, format!("bad price {}", f[2])))?;
        let stock = whole(&f[3], 6).ok_or_else(|| ShopError::new(n, format!("bad stock {}", f[3])))?;
        if find(&products, &f[0]).is_some() {
            return Err(ShopError::new(n, format!("duplicate sku {}", f[0])));
        }
        products.push(Product { sku: f[0].clone(), category: f[1].clone(), price, stock, name: f[4..].join(" ") });
    }
    Ok(products)
}

pub fn find<'a>(catalog: &'a [Product], sku: &str) -> Option<&'a Product> {
    catalog.iter().find(|p| p.sku == sku)
}
