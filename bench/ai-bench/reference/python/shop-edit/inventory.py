"""Stock: orders are taken in file order while there is enough of every item."""


def check(orders, catalog):
    """([(order, short sku or None)], stock left after the accepted orders).

    An order is rejected, as a whole, when an item needs more than is left; `short` is the
    first such item. A rejected order takes nothing from the stock.
    """
    left = {sku: p.stock for sku, p in catalog.items()}
    results = []
    for order in orders:
        short = next((sku for sku, qty in order.items if qty > left[sku]), None)
        if short is None:
            for sku, qty in order.items:
                left[sku] -= qty
        results.append((order, short))
    return results, left
