// The journal: one entry per line, `<date> <category> <amount>`.
import { parseAmount } from "./money.ts";

export class JournalError extends Error {}

export interface Entry {
  date: string; // YYYY-MM-DD
  category: string;
  cents: number;
}

/** The fields of a line: separated by runs of spaces and tabs. */
function fields(line: string): string[] {
  return line.split(/[ \t]+/).filter((f) => f !== "");
}

function validDate(text: string): boolean {
  const m = /^([0-9]{4})-([0-9]{2})-([0-9]{2})$/.exec(text);
  if (!m) return false;
  const month = Number(m[2]);
  const day = Number(m[3]);
  return month >= 1 && month <= 12 && day >= 1 && day <= 31;
}

/** A lowercase ASCII letter, then lowercase letters, digits and `-`. */
function validCategory(text: string): boolean {
  return /^[a-z][a-z0-9-]*$/.test(text);
}

function parseLine(number: number, line: string): Entry {
  const parts = fields(line);
  if (parts.length !== 3) throw new JournalError(`line ${number}: expected date, category and amount`);
  const [date, category, amount] = parts;
  if (!validDate(date)) throw new JournalError(`line ${number}: bad date`);
  if (!validCategory(category)) throw new JournalError(`line ${number}: bad category`);
  const cents = parseAmount(amount);
  if (cents === null) throw new JournalError(`line ${number}: bad amount`);
  return { date, category, cents };
}

/** Every entry, in input order. Blank lines and `#` comments are skipped. */
export function parseJournal(text: string): Entry[] {
  const entries: Entry[] = [];
  text.split("\n").forEach((raw, i) => {
    const line = raw.replace(/^[ \t\r]+|[ \t\r]+$/g, "");
    if (line === "" || line.startsWith("#")) return;
    entries.push(parseLine(i + 1, line));
  });
  return entries;
}
