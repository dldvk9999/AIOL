"""The journal: one entry per line, `<date> <category> <amount>`."""
from dataclasses import dataclass

import money


class JournalError(Exception):
    pass


@dataclass
class Entry:
    date: str  # YYYY-MM-DD
    category: str
    cents: int
    note: str  # the fields after the amount, joined by single spaces; "" if none


def fields(line):
    """The fields of a line: separated by runs of spaces and tabs."""
    return [f for f in line.replace("\t", " ").split(" ") if f]


def valid_date(text):
    if len(text) != 10 or text[4] != "-" or text[7] != "-":
        return False
    year, month, day = text[:4], text[5:7], text[8:]
    if not all(p.isascii() and p.isdigit() for p in (year, month, day)):
        return False
    return 1 <= int(month) <= 12 and 1 <= int(day) <= 31


def valid_category(text):
    """A lowercase ASCII letter, then lowercase letters, digits and `-`."""
    allowed = "abcdefghijklmnopqrstuvwxyz0123456789-"
    return text != "" and text[0].isalpha() and text[0] in allowed and all(c in allowed for c in text)


def parse_line(number, line):
    parts = fields(line)
    if len(parts) < 3:
        raise JournalError(f"line {number}: expected date, category and amount")
    date, category, amount = parts[:3]
    if not valid_date(date):
        raise JournalError(f"line {number}: bad date")
    if not valid_category(category):
        raise JournalError(f"line {number}: bad category")
    cents = money.parse(amount)
    if cents is None:
        raise JournalError(f"line {number}: bad amount")
    return Entry(date, category, cents, " ".join(parts[3:]))


def parse(text):
    """Every entry, in input order. Blank lines and `#` comments are skipped."""
    entries = []
    for number, line in enumerate(text.split("\n"), start=1):
        line = line.strip(" \t\r")
        if line == "" or line.startswith("#"):
            continue
        entries.append(parse_line(number, line))
    return entries
