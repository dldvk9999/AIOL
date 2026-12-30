"""Discount codes. A code takes an amount off some lines of an order."""
import money

CODES = ["SAVE10", "BULK5", "BOOKS2", "SHIPFREE"]


def is_known(code):
    return code in CODES


def free_shipping(codes):
    """SHIPFREE takes nothing off the lines; the order pays no shipping."""
    return "SHIPFREE" in codes


def line_discount(code, line):
    """What `code` takes off one priced line (never more than the line total)."""
    if code == "SAVE10":
        # 10% off every line.
        return money.percent_down(line.total, 10)
    if code == "BULK5":
        # 5% off lines of 10 or more.
        return money.percent_down(line.total, 5) if line.qty >= 10 else 0
    if code == "BOOKS2":
        # 2.00 off each book.
        return min(200 * line.qty, line.total) if line.category == "books" else 0
    return 0
