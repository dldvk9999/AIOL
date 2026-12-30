// Discount codes. A code takes an amount off some lines of an order.
import * as money from "./money.ts";
import type { Line } from "./pricing.ts";

export const CODES = ["SAVE10", "BULK5", "BOOKS2"];

export function isKnown(code: string): boolean {
  return CODES.includes(code);
}

/** What `code` takes off one priced line (never more than the line total). */
export function lineDiscount(code: string, line: Line): number {
  if (code === "SAVE10") {
    // 10% off every line.
    return money.percentDown(line.total, 10);
  }
  if (code === "BULK5") {
    // 5% off lines of 10 or more.
    return line.qty >= 10 ? money.percentDown(line.total, 5) : 0;
  }
  if (code === "BOOKS2") {
    // 2.00 off each book.
    return line.category === "books" ? Math.min(200 * line.qty, line.total) : 0;
  }
  return 0;
}
