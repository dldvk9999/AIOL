// Shipping: free for orders of only digital products and for goods of 50.00 or more.
import type { Line } from "./pricing.ts";

const FEE = 499;
const FREE_FROM = 5000;

export function fee(lines: Line[], goodsAfterDiscount: number): number {
  if (lines.every((line) => line.category === "digital")) return 0;
  if (goodsAfterDiscount >= FREE_FROM) return 0;
  return FEE;
}
