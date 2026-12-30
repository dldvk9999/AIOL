# shop-edit (change an existing program spread over many files)

This workspace already contains a working order-desk program, split into twelve source files. Read it first and change it; do not rewrite it from scratch.

The program is started as `main invoice|stock|sales <catalog> <orders>`. It reads a catalog file (one product per line: SKU, category, price, stock and name) and an orders file (lines `<order> <sku> <qty>` and `<order> code <code>`), checks the orders against the stock, and prints one report. The code has the exact rules, formats and messages.

Make two changes:

1. **Bug:** `stock` takes the items of rejected orders off the stock too, so a product can even show a negative count. It must take off only the accepted orders: the ones that `invoice` does not print as `rejected`.

2. **Feature:** an order may use two discount codes, and there is a new code.

   - An order may now have up to two `code` lines, with different codes. A `code` line with a code that the order already has is an error `order <id> already has code <code>`, and any other third code is an error `order <id> has too many codes`. These replace the error `order <id> already has a code`. An unknown code is still `unknown code <code>`, checked before these.
   - The codes apply in the order of their lines. On each line of the order, a code takes off what it took before, but never more than what is left of that line after the codes before it. Tax is still charged on what is left of each line.
   - The new code `SHIPFREE` takes nothing off the lines, and an order with it pays no shipping.
   - `invoice` prints one line `discount <code> <amount>` for each code of the order, in order, where the amount is minus what that code took off the whole order. A code that took nothing prints `0.00`, as a code already does today.

Everything else must keep working exactly as before, including `sales` (which counts what is left of each line after all of its codes), the other error messages and the exit codes.

## Example

Catalog:

```
B1 books 2.10 5 Short Poems
T1 food 2.00 50 Tea
```

Orders:

```
A1 B1 2
A1 T1 10
A1 code SAVE10
A1 code BOOKS2
A2 T1 1
A2 code SHIPFREE
```

`main invoice catalog.txt orders.txt` prints:

```
order A1
  2 x Short Poems (B1) 2.10 = 4.20
  10 x Tea (T1) 2.00 = 20.00
  goods 24.20
  discount SAVE10 -2.42
  discount BOOKS2 -3.78
  tax 0.90
  shipping 4.99
  total 23.89
order A2
  1 x Tea (T1) 2.00 = 2.00
  goods 2.00
  discount SHIPFREE 0.00
  tax 0.10
  shipping 0.00
  total 2.10
```

On the books line, `SAVE10` takes 0.42 of 4.20 first, so `BOOKS2` (2.00 off each book, 4.00 here) can take only the 3.78 that is left.
