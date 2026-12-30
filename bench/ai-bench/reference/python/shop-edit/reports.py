"""The three reports: invoice, stock and sales. Each returns its output lines."""
import money
import pricing


def invoice(results, catalog):
    out = []
    for order, short in results:
        if short is not None:
            out.append(f"order {order.id} rejected: not enough {short}")
            continue
        p = pricing.price(order, catalog)
        out.append(f"order {p.id}")
        for line in p.lines:
            out.append(f"  {line.qty} x {line.name} ({line.sku}) {money.fmt(line.unit)} = {money.fmt(line.total)}")
        out.append(f"  goods {money.fmt(p.goods)}")
        for code, amount in p.code_totals:
            out.append(f"  discount {code} {money.fmt(-amount)}")
        out.append(f"  tax {money.fmt(p.tax)}")
        out.append(f"  shipping {money.fmt(p.shipping)}")
        out.append(f"  total {money.fmt(p.total)}")
    return out


def stock(left, catalog):
    """What is left of each product after the accepted orders, in catalog order."""
    out = []
    for sku in catalog:
        out.append(f"{sku} {left[sku]}" + (" (sold out)" if left[sku] == 0 else ""))
    return out


def sales(results, catalog):
    """Units and amount (after discounts, before tax) per category, then the accepted orders' total."""
    per = {}
    count, grand = 0, 0
    for order, short in results:
        if short is not None:
            continue
        p = pricing.price(order, catalog)
        count += 1
        grand += p.total
        for line in p.lines:
            units, amount = per.get(line.category, (0, 0))
            per[line.category] = (units + line.qty, amount + line.total - line.discount)
    out = []
    seen = []
    for product in catalog.values():
        if product.category in per and product.category not in seen:
            seen.append(product.category)
            units, amount = per[product.category]
            out.append(f"{product.category} {units} units {money.fmt(amount)}")
    out.append(f"total {count} orders {money.fmt(grand)}")
    return out
