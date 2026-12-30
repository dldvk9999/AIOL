// The three reports: invoice, stock and sales. Each returns its output lines.
import * as money from "./money.ts";
import * as pricing from "./pricing.ts";
import type { Product } from "./catalog.ts";
import type { Result } from "./inventory.ts";
import type { Order } from "./orders.ts";

export function invoice(results: Result[], catalog: Map<string, Product>): string[] {
  const out: string[] = [];
  for (const [order, short] of results) {
    if (short !== null) {
      out.push(`order ${order.id} rejected: not enough ${short}`);
      continue;
    }
    const p = pricing.price(order, catalog);
    out.push(`order ${p.id}`);
    for (const line of p.lines) {
      out.push(`  ${line.qty} x ${line.name} (${line.sku}) ${money.fmt(line.unit)} = ${money.fmt(line.total)}`);
    }
    out.push(`  goods ${money.fmt(p.goods)}`);
    if (p.code !== null) out.push(`  discount ${p.code} ${money.fmt(-p.discount)}`);
    out.push(`  tax ${money.fmt(p.tax)}`);
    out.push(`  shipping ${money.fmt(p.shipping)}`);
    out.push(`  total ${money.fmt(p.total)}`);
  }
  return out;
}

/** What is left of each product after the accepted orders, in catalog order. */
export function stock(orders: Order[], catalog: Map<string, Product>): string[] {
  const left = new Map<string, number>();
  for (const [sku, p] of catalog) left.set(sku, p.stock);
  for (const order of orders) {
    for (const [sku, qty] of order.items) left.set(sku, left.get(sku)! - qty);
  }
  const out: string[] = [];
  for (const sku of catalog.keys()) {
    const n = left.get(sku)!;
    out.push(`${sku} ${n}` + (n === 0 ? " (sold out)" : ""));
  }
  return out;
}

/** Units and amount (after discounts, before tax) per category, then the accepted orders' total. */
export function sales(results: Result[], catalog: Map<string, Product>): string[] {
  const per = new Map<string, [number, number]>();
  let count = 0;
  let grand = 0;
  for (const [order, short] of results) {
    if (short !== null) continue;
    const p = pricing.price(order, catalog);
    count += 1;
    grand += p.total;
    for (const line of p.lines) {
      const [units, amount] = per.get(line.category) ?? [0, 0];
      per.set(line.category, [units + line.qty, amount + line.total - line.discount]);
    }
  }
  const out: string[] = [];
  const seen: string[] = [];
  for (const product of catalog.values()) {
    const entry = per.get(product.category);
    if (entry && !seen.includes(product.category)) {
      seen.push(product.category);
      out.push(`${product.category} ${entry[0]} units ${money.fmt(entry[1])}`);
    }
  }
  out.push(`total ${count} orders ${money.fmt(grand)}`);
  return out;
}
