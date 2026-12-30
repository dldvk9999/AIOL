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
        self.by_code = []  # what each code took off this line
        self.tax = 0


class Priced:
    def __init__(self, order, lines, shipping_fee):
        self.id = order.id
        self.codes = order.codes
        self.lines = lines
        # What each code took off the whole order, in the order of the codes.
        self.code_totals = [(code, sum(line.by_code[i] for line in lines)) for i, code in enumerate(order.codes)]
        self.goods = sum(line.total for line in lines)
        self.discount = sum(line.discount for line in lines)
        self.tax = sum(line.tax for line in lines)
        self.shipping = shipping_fee
        self.total = self.goods - self.discount + self.tax + self.shipping


def price(order, catalog):
    lines = []
    for sku, qty in order.items:
        line = Line(catalog[sku], qty)
        # Codes apply in order, each limited to what is left of the line.
        left = line.total
        for code in order.codes:
            d = min(discounts.line_discount(code, line), left)
            line.by_code.append(d)
            left -= d
        line.discount = line.total - left
        # Tax is charged on what is left of the line after its discount.
        line.tax = tax.tax(line.total - line.discount, line.category)
        lines.append(line)
    goods_after_discount = sum(line.total - line.discount for line in lines)
    fee = 0 if discounts.free_shipping(order.codes) else shipping.fee(lines, goods_after_discount)
    return Priced(order, lines, fee)
