// The catalog file: one product per line, `<sku> <category> <price> <stock> <name>`.
import * as money from "./money.ts";
import { ShopError } from "./errors.ts";
import { contentLines, whole } from "./text.ts";

export interface Product {
  sku: string;
  category: string;
  price: number; // cents
  stock: number;
  name: string;
}

/** Products by SKU, in file order. The name is the rest of the line, joined by single spaces. */
export function parseCatalog(text: string): Map<string, Product> {
  const products = new Map<string, Product>();
  for (const [n, f] of contentLines(text)) {
    if (f.length < 5) throw new ShopError(n, "expected <sku> <category> <price> <stock> <name>");
    const [sku, category] = f;
    const price = money.parse(f[2]);
    if (price === null) throw new ShopError(n, `bad price ${f[2]}`);
    const stock = whole(f[3], 6);
    if (stock === null) throw new ShopError(n, `bad stock ${f[3]}`);
    if (products.has(sku)) throw new ShopError(n, `duplicate sku ${sku}`);
    products.set(sku, { sku, category, price, stock, name: f.slice(4).join(" ") });
  }
  return products;
}
