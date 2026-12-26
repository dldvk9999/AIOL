"""The reports: each returns the lines to print."""
import money


def balance(entries):
    """The total of each category, by name, then the overall total."""
    if not entries:
        return ["no entries"]
    totals = {}
    for e in entries:
        totals[e.category] = totals.get(e.category, 0) + e.cents
    lines = [f"{category} {money.show(totals[category])}" for category in sorted(totals)]
    lines.append(f"total {money.show(sum(e.cents for e in entries))}")
    return lines


def monthly(entries):
    """The total of each month (`YYYY-MM`), oldest first."""
    if not entries:
        return ["no entries"]
    totals = {}
    for e in entries:
        month = e.date[:7]
        totals[month] = totals.get(month, 0) + e.cents
    return [f"{month} {money.show(totals[month])}" for month in sorted(totals)]


def ascii_lower(text):
    return "".join(chr(ord(c) + 32) if "A" <= c <= "Z" else c for c in text)


def find(entries, text):
    """The entries whose note contains `text` (ignoring ASCII case), then their total."""
    wanted = ascii_lower(text)
    found = [e for e in entries if wanted in ascii_lower(e.note)]
    if not found:
        return ["no entries"]
    lines = [f"{e.date} {e.category} {money.show(e.cents)} {e.note}" for e in found]
    lines.append(f"total {money.show(sum(e.cents for e in found))}")
    return lines


def top(entries, count):
    """The `count` biggest expenses (lowest amounts) among the negative ones, ties in input order."""
    spent = [e for e in entries if e.cents < 0]
    if not spent:
        return ["no expenses"]
    spent.sort(key=lambda e: e.cents)
    return [f"{e.date} {e.category} {money.show(e.cents)}" for e in spent[:count]]
