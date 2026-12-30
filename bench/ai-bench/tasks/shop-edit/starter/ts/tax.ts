// Sales tax, in percent of what the customer pays for a line, by product category.
import * as money from "./money.ts";

const RATES: Record<string, number> = { food: 5, books: 0, digital: 0 };
const DEFAULT_RATE = 10;

export function rate(category: string): number {
  return Object.hasOwn(RATES, category) ? RATES[category] : DEFAULT_RATE;
}

export function tax(amount: number, category: string): number {
  return money.percentRound(amount, rate(category));
}
