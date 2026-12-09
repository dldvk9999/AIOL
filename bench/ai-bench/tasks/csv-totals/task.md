# csv-totals

Write a command-line program that totals a CSV order list read from standard input.

- Line endings (`\n` or `\r\n`) are not part of the line.
- The first line is a header and is ignored. Blank lines (empty or only spaces) are ignored.
- Every other line has exactly three comma-separated fields: `item,qty,price`. Surrounding spaces of each field are ignored. `item` is non-empty text without commas, `qty` is a non-negative integer, `price` is a non-negative decimal number such as `3`, `3.5` or `3.50`.
- Output one line per distinct item, sorted by item name (byte order): `<item> <total qty> <total amount>`, where the amount is the sum of `qty * price` over the item's lines, printed with exactly two decimals (the test inputs never need rounding: no price has more than two decimals). Then a final line `TOTAL <sum of all amounts>` with two decimals.
- If any line is invalid, print nothing to standard output, print `line <n>: invalid` to standard error, where `<n>` is the 1-based line number of the first invalid line (the header is line 1), and exit with code 1.
- Input with only a header (or nothing) prints `TOTAL 0.00`.

Example input:

```
item,qty,price
apple,3,0.50
pear,1,2.25
apple,2,0.50
```

Output:

```
apple 5 2.50
pear 1 2.25
TOTAL 4.75
```
