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


def top(entries, count):
    """The `count` biggest expenses (lowest amounts) among the negative ones, ties in input order."""
    spent = [e for e in entries if e.cents < 0]
    if not spent:
        return ["no expenses"]
    spent.sort(key=lambda e: e.cents)
    return [f"{e.date} {e.category} {money.show(e.cents)}" for e in spent[:count]]
