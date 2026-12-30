// The orders file: lines `<order> <sku> <qty>` and `<order> code <code>`, grouped by order id.
import * as discounts from "./discounts.ts";
import type { Product } from "./catalog.ts";
import { ShopError } from "./errors.ts";
import { contentLines, whole } from "./text.ts";

export interface Order {
  id: string;
  items: [string, number][]; // [sku, qty] in the order they first appear
  code: string | null;
}

/** Orders in the order their ids first appear. Orders with no items are left out. */
export function parseOrders(text: string, catalog: Map<string, Product>): Order[] {
  const orders = new Map<string, Order>();
  for (const [n, f] of contentLines(text)) {
    if (f.length !== 3) throw new ShopError(n, "expected <order> <sku> <qty> or <order> code <code>");
    const id = f[0];
    if (!orders.has(id)) orders.set(id, { id, items: [], code: null });
    const order = orders.get(id)!;
    if (f[1] === "code") {
      if (!discounts.isKnown(f[2])) throw new ShopError(n, `unknown code ${f[2]}`);
      if (order.code !== null) throw new ShopError(n, `order ${id} already has a code`);
      order.code = f[2];
      continue;
    }
    if (!catalog.has(f[1])) throw new ShopError(n, `unknown sku ${f[1]}`);
    const qty = whole(f[2], 3);
    if (qty === null || qty === 0) throw new ShopError(n, `bad quantity ${f[2]}`);
    const item = order.items.find((it) => it[0] === f[1]);
    // The same product again: one line with the quantities added.
    if (item) item[1] += qty;
    else order.items.push([f[1], qty]);
  }
  return [...orders.values()].filter((o) => o.items.length > 0);
}
