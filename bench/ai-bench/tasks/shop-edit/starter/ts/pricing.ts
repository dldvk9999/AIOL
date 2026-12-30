// What an order costs: its lines, discount, tax and shipping.
import * as discounts from "./discounts.ts";
import * as shipping from "./shipping.ts";
import * as tax from "./tax.ts";
import type { Product } from "./catalog.ts";
import type { Order } from "./orders.ts";

export interface Line {
  sku: string;
  name: string;
  category: string;
  qty: number;
  unit: number;
  total: number;
  discount: number;
  tax: number;
}

export interface Priced {
  id: string;
  code: string | null;
  lines: Line[];
  goods: number;
  discount: number;
  tax: number;
  shipping: number;
  total: number;
}

const sum = (xs: number[]): number => xs.reduce((a, b) => a + b, 0);

export function price(order: Order, catalog: Map<string, Product>): Priced {
  const lines: Line[] = [];
  for (const [sku, qty] of order.items) {
    const p = catalog.get(sku)!;
    const line: Line = { sku, name: p.name, category: p.category, qty, unit: p.price, total: p.price * qty, discount: 0, tax: 0 };
    if (order.code !== null) line.discount = discounts.lineDiscount(order.code, line);
    // Tax is charged on what is left of the line after its discount.
    line.tax = tax.tax(line.total - line.discount, line.category);
    lines.push(line);
  }
  const goods = sum(lines.map((l) => l.total));
  const discount = sum(lines.map((l) => l.discount));
  const taxes = sum(lines.map((l) => l.tax));
  const ship = shipping.fee(lines, goods - discount);
  return { id: order.id, code: order.code, lines, goods, discount, tax: taxes, shipping: ship, total: goods - discount + taxes + ship };
}
