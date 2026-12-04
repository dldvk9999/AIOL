# inventory-edit (change existing code)

This workspace already contains a working inventory program. Read it first and change it; do not rewrite it from scratch.

The program keeps stock counts in `inventory.json` in the current directory and supports:

- `add <sku> <qty>` — adds `qty` units; prints `<sku> <new qty>`.
- `remove <sku> <qty>` — removes `qty` units; prints `<sku> <new qty>`.
- `show` — prints every SKU as `<sku> <qty>`, sorted by SKU.

Make two changes:

1. **Bug:** `remove` can currently make a count negative. Removing more units than are in stock (or removing an unknown SKU) must instead print `error: not enough <sku>` to standard error, exit with code 1 and leave the file unchanged.
2. **Feature:** add a command `low <threshold>` that prints the SKUs whose quantity is below `threshold`, one per line as `<sku> <qty>`, lowest quantity first, then by SKU. If there are none, print `all stocked`.

Everything else must keep working exactly as before (including the existing error messages).
