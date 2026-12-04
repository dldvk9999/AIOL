"""Inventory: stock counts kept in inventory.json."""
import json
import os
import sys

FILE = "inventory.json"
USAGE = "usage: inventory add <sku> <qty> | remove <sku> <qty> | show"


def usage():
    print(USAGE, file=sys.stderr)
    sys.exit(2)


def load():
    if not os.path.exists(FILE):
        return {}
    with open(FILE) as f:
        return json.load(f)


def save(stock):
    with open(FILE, "w") as f:
        json.dump(stock, f)


def parse_qty(text):
    if not text.isascii() or not text.isdigit() or int(text) == 0:
        print("error: invalid quantity", file=sys.stderr)
        sys.exit(1)
    return int(text)


def change(stock, sku, delta):
    stock[sku] = stock.get(sku, 0) + delta
    return stock[sku]


def main():
    args = sys.argv[1:]
    if not args:
        usage()
    cmd = args[0]
    stock = load()
    if cmd in ("add", "remove"):
        if len(args) != 3:
            usage()
        sku, qty = args[1], parse_qty(args[2])
        new = change(stock, sku, qty if cmd == "add" else -qty)
        save(stock)
        print(f"{sku} {new}")
    elif cmd == "show":
        if not stock:
            print("empty")
        for sku in sorted(stock):
            print(f"{sku} {stock[sku]}")
    else:
        usage()


main()
