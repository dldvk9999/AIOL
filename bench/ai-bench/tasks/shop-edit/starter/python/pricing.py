"""What an order costs: its lines, discount, tax and shipping."""
import discounts
import shipping
import tax


class Line:
    def __init__(self, product, qty):
        self.sku = product.sku
        self.name = product.name
        self.category = product.category
        self.qty = qty
        self.unit = product.price
        self.total = product.price * qty
        self.discount = 0
        self.tax = 0


class Priced:
    def __init__(self, order, lines, shipping_fee):
        self.id = order.id
        self.code = order.code
        self.lines = lines
        self.goods = sum(line.total for line in lines)
        self.discount = sum(line.discount for line in lines)
        self.tax = sum(line.tax for line in lines)
        self.shipping = shipping_fee
        self.total = self.goods - self.discount + self.tax + self.shipping


def price(order, catalog):
    lines = []
    for sku, qty in order.items:
        line = Line(catalog[sku], qty)
        if order.code is not None:
            line.discount = discounts.line_discount(order.code, line)
        # Tax is charged on what is left of the line after its discount.
        line.tax = tax.tax(line.total - line.discount, line.category)
        lines.append(line)
    goods_after_discount = sum(line.total - line.discount for line in lines)
    return Priced(order, lines, shipping.fee(lines, goods_after_discount))
