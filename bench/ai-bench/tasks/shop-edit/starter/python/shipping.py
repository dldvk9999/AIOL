"""Shipping: free for orders of only digital products and for goods of 50.00 or more."""

FEE = 499
FREE_FROM = 5000


def fee(lines, goods_after_discount):
    if all(line.category == "digital" for line in lines):
        return 0
    if goods_after_discount >= FREE_FROM:
        return 0
    return FEE
