"""The orders file: lines `<order> <sku> <qty>` and `<order> code <code>`, grouped by order id."""
import discounts
from errors import ShopError
from text import content_lines, whole


class Order:
    def __init__(self, oid):
        self.id = oid
        self.items = []  # [sku, qty] in the order they first appear
        self.codes = []  # at most two, different, in the order of their lines


def parse_orders(text, catalog):
    """Orders in the order their ids first appear. Orders with no items are left out."""
    orders = {}
    for n, f in content_lines(text):
        if len(f) != 3:
            raise ShopError(n, "expected <order> <sku> <qty> or <order> code <code>")
        oid = f[0]
        if oid not in orders:
            orders[oid] = Order(oid)
        order = orders[oid]
        if f[1] == "code":
            if not discounts.is_known(f[2]):
                raise ShopError(n, f"unknown code {f[2]}")
            if f[2] in order.codes:
                raise ShopError(n, f"order {oid} already has code {f[2]}")
            if len(order.codes) == 2:
                raise ShopError(n, f"order {oid} has too many codes")
            order.codes.append(f[2])
            continue
        if f[1] not in catalog:
            raise ShopError(n, f"unknown sku {f[1]}")
        qty = whole(f[2], 3)
        if qty is None or qty == 0:
            raise ShopError(n, f"bad quantity {f[2]}")
        for item in order.items:
            if item[0] == f[1]:
                # The same product again: one line with the quantities added.
                item[1] += qty
                break
        else:
            order.items.append([f[1], qty])
    return [o for o in orders.values() if o.items]
