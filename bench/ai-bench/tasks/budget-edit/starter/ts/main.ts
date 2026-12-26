// Budget report: reads a journal from standard input and prints one report.
import { readFileSync } from "node:fs";
import { JournalError, parseJournal } from "./journal.ts";
import { balance, monthly, top } from "./report.ts";

const USAGE = "usage: main balance | monthly | top <n>";

/** `top`'s argument: a whole number from 1 to 100, or null. */
function parseCount(text: string): number | null {
  if (!/^[0-9]{1,3}$/.test(text)) return null;
  const n = Number(text);
  return n >= 1 && n <= 100 ? n : null;
}

function main(args: string[]): number {
  const command = args[0] ?? "";
  let count: number | null = null;
  if ((command === "balance" || command === "monthly") && args.length === 1) {
    count = null;
  } else if (command === "top" && args.length === 2) {
    count = parseCount(args[1]);
    if (count === null) {
      process.stderr.write(USAGE + "\n");
      return 2;
    }
  } else {
    process.stderr.write(USAGE + "\n");
    return 2;
  }
  let entries;
  try {
    entries = parseJournal(readFileSync(0, "utf8"));
  } catch (e) {
    if (e instanceof JournalError) {
      process.stderr.write(`error: ${e.message}\n`);
      return 1;
    }
    throw e;
  }
  let lines: string[];
  if (command === "balance") lines = balance(entries);
  else if (command === "monthly") lines = monthly(entries);
  else lines = top(entries, count!);
  for (const line of lines) process.stdout.write(line + "\n");
  return 0;
}

process.exitCode = main(process.argv.slice(2));
