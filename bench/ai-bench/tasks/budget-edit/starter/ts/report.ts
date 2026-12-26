// The reports: each returns the lines to print.
import type { Entry } from "./journal.ts";
import { showAmount } from "./money.ts";

function byteOrder(a: string, b: string): number {
  return a < b ? -1 : a > b ? 1 : 0;
}

/** The total of each category, by name, then the overall total. */
export function balance(entries: Entry[]): string[] {
  if (entries.length === 0) return ["no entries"];
  const totals = new Map<string, number>();
  for (const e of entries) totals.set(e.category, (totals.get(e.category) ?? 0) + e.cents);
  const lines = [...totals.keys()].sort(byteOrder).map((c) => `${c} ${showAmount(totals.get(c)!)}`);
  lines.push(`total ${showAmount(entries.reduce((sum, e) => sum + e.cents, 0))}`);
  return lines;
}

/** The total of each month (`YYYY-MM`), oldest first. */
export function monthly(entries: Entry[]): string[] {
  if (entries.length === 0) return ["no entries"];
  const totals = new Map<string, number>();
  for (const e of entries) {
    const month = e.date.slice(0, 7);
    totals.set(month, (totals.get(month) ?? 0) + e.cents);
  }
  return [...totals.keys()].sort(byteOrder).map((m) => `${m} ${showAmount(totals.get(m)!)}`);
}

/** The `count` biggest expenses (lowest amounts) among the negative ones, ties in input order. */
export function top(entries: Entry[], count: number): string[] {
  const spent = entries.filter((e) => e.cents < 0);
  if (spent.length === 0) return ["no expenses"];
  spent.sort((a, b) => a.cents - b.cents);
  return spent.slice(0, count).map((e) => `${e.date} ${e.category} ${showAmount(e.cents)}`);
}
