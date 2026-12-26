"""Budget report: reads a journal from standard input and prints one report."""
import sys

import journal
import report

USAGE = "usage: main balance | monthly | top <n>"


def parse_count(text):
    """`top`'s argument: a whole number from 1 to 100, or None."""
    if not (text.isascii() and text.isdigit()) or len(text) > 3:
        return None
    n = int(text)
    return n if 1 <= n <= 100 else None


def main(argv):
    args = argv[1:]
    command = args[0] if args else ""
    if command in ("balance", "monthly") and len(args) == 1:
        count = None
    elif command == "top" and len(args) == 2:
        count = parse_count(args[1])
        if count is None:
            print(USAGE, file=sys.stderr)
            return 2
    else:
        print(USAGE, file=sys.stderr)
        return 2
    try:
        entries = journal.parse(sys.stdin.read())
    except journal.JournalError as e:
        print(f"error: {e}", file=sys.stderr)
        return 1
    if command == "balance":
        lines = report.balance(entries)
    elif command == "monthly":
        lines = report.monthly(entries)
    else:
        lines = report.top(entries, count)
    for line in lines:
        print(line)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
