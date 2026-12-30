"""Order desk: reads a catalog and an orders file and prints one report."""
import sys

import inventory
import reports
from catalog import parse_catalog
from errors import ShopError
from orders import parse_orders

USAGE = "usage: main invoice|stock|sales <catalog> <orders>"


def read(path):
    try:
        with open(path, encoding="utf-8", newline="") as f:
            return f.read()
    except OSError:
        print(f"error: cannot read {path}")
        sys.exit(1)


def main():
    args = sys.argv[1:]
    if len(args) != 3 or args[0] not in ("invoice", "stock", "sales"):
        print(USAGE)
        sys.exit(2)
    command, catalog_path, orders_path = args
    catalog_text = read(catalog_path)
    orders_text = read(orders_path)
    try:
        catalog = parse_catalog(catalog_text)
    except ShopError as e:
        print(f"error: {catalog_path}:{e.line}: {e.message}")
        sys.exit(1)
    try:
        orders = parse_orders(orders_text, catalog)
    except ShopError as e:
        print(f"error: {orders_path}:{e.line}: {e.message}")
        sys.exit(1)
    results, _left = inventory.check(orders, catalog)
    if command == "invoice":
        lines = reports.invoice(results, catalog)
    elif command == "stock":
        lines = reports.stock(orders, catalog)
    else:
        lines = reports.sales(results, catalog)
    sys.stdout.write("".join(line + "\n" for line in lines))


main()
