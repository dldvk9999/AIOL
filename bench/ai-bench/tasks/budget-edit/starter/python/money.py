"""Amounts are kept as whole cents (int)."""


def parse(text):
    """`12`, `-3.5`, `0.25` as cents, or None: at most 9 digits before the point, 1 or 2 after it."""
    negative = text.startswith("-")
    body = text[1:] if negative else text
    whole, dot, frac = body.partition(".")
    if not (whole.isascii() and whole.isdigit()) or len(whole) > 9:
        return None
    if dot and not (frac.isascii() and frac.isdigit() and len(frac) <= 2):
        return None
    cents = int(whole) * 100 + int(frac.ljust(2, "0") if dot else "0")
    return -cents if negative else cents


def show(cents):
    """Cents as `-12.50`, `3.00`."""
    whole = abs(cents) // 100 * (1 if cents >= 0 else -1)
    return f"{whole}.{abs(cents) % 100:02d}"
