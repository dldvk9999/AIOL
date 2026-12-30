"""Amounts of money, kept as whole cents."""
from text import whole


def parse(text):
    """Cents for `12.34` or `12` (1 to 6 digits, then optionally `.` and two digits), or None."""
    units, dot, cents = text.partition(".")
    u = whole(units, 6)
    if u is None:
        return None
    if not dot:
        return u * 100
    c = whole(cents, 2)
    if c is None or len(cents) != 2:
        return None
    return u * 100 + c


def fmt(cents):
    """`12.34`, `-0.50`, `0.00`."""
    sign = "-" if cents < 0 else ""
    c = abs(cents)
    return f"{sign}{c // 100}.{c % 100:02d}"


def percent_down(cents, pct):
    """`pct` percent of a non-negative amount, rounded down to the cent."""
    return cents * pct // 100


def percent_round(cents, pct):
    """`pct` percent of a non-negative amount, to the nearest cent (half a cent rounds up)."""
    return (cents * pct + 50) // 100
