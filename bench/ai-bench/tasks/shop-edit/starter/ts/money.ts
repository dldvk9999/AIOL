// Amounts of money, kept as whole cents.
import { whole } from "./text.ts";

/** Cents for `12.34` or `12` (1 to 6 digits, then optionally `.` and two digits), or null. */
export function parse(text: string): number | null {
  const dot = text.indexOf(".");
  const units = dot < 0 ? text : text.slice(0, dot);
  const u = whole(units, 6);
  if (u === null) return null;
  if (dot < 0) return u * 100;
  const cents = text.slice(dot + 1);
  const c = whole(cents, 2);
  if (c === null || cents.length !== 2) return null;
  return u * 100 + c;
}

/** `12.34`, `-0.50`, `0.00`. */
export function fmt(cents: number): string {
  const sign = cents < 0 ? "-" : "";
  const c = Math.abs(cents);
  return `${sign}${Math.floor(c / 100)}.${String(c % 100).padStart(2, "0")}`;
}

/** `pct` percent of a non-negative amount, rounded down to the cent. */
export function percentDown(cents: number, pct: number): number {
  return Math.floor((cents * pct) / 100);
}

/** `pct` percent of a non-negative amount, to the nearest cent (half a cent rounds up). */
export function percentRound(cents: number, pct: number): number {
  return Math.floor((cents * pct + 50) / 100);
}
