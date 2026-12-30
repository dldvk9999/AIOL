// Stock: orders are taken in file order while there is enough of every item.
import type { Product } from "./catalog.ts";
import type { Order } from "./orders.ts";

export type Result = [Order, string | null];

/**
 * [[order, short sku or null]], stock left after the accepted orders.
 * An order is rejected, as a whole, when an item needs more than is left; `short` is the first
 * such item. A rejected order takes nothing from the stock.
 */
export function check(orders: Order[], catalog: Map<string, Product>): [Result[], Map<string, number>] {
  const left = new Map<string, number>();
  for (const [sku, p] of catalog) left.set(sku, p.stock);
  const results: Result[] = [];
  for (const order of orders) {
    const item = order.items.find(([sku, qty]) => qty > left.get(sku)!);
    const short = item ? item[0] : null;
    if (short === null) for (const [sku, qty] of order.items) left.set(sku, left.get(sku)! - qty);
    results.push([order, short]);
  }
  return [results, left];
}
