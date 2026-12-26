// Amounts are kept as whole cents (integers well inside the safe range).

/** `12`, `-3.5`, `0.25` as cents, or null: at most 9 digits before the point, 1 or 2 after it. */
export function parseAmount(text: string): number | null {
  const m = /^(-?)([0-9]{1,9})(?:\.([0-9]{1,2}))?$/.exec(text);
  if (!m) return null;
  const cents = Number(m[2]) * 100 + Number((m[3] ?? "0").padEnd(2, "0"));
  return m[1] === "-" ? -cents : cents;
}

/** Cents as `-12.50`, `3.00`. */
export function showAmount(cents: number): string {
  const whole = Math.trunc(cents / 100);
  const frac = Math.abs(cents) % 100;
  return `${whole}.${String(frac).padStart(2, "0")}`;
}
