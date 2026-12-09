# invoice

Write a command-line program that prints an invoice from line items read from standard input.

- Line endings (`\n` or `\r\n`) are not part of the line.
- Each non-blank line is `<description>;<unit price>;<quantity>;<discount %>`. Surrounding spaces of each field are ignored. The description is non-empty. The unit price is a non-negative decimal number written as digits with an optional `.` and up to four more digits (`12`, `0.5`, `3.9999`). The quantity is a positive integer. The discount is an integer from 0 to 100.
- The first argument is the tax rate in percent, a non-negative decimal number in the same format as a price (`10`, `7.25`). Without an argument the rate is `0`.
- A line's amount is `unit price × quantity × (100 − discount) / 100`, rounded to cents (two decimals), halves away from zero: `0.125` becomes `0.13`, `1.005` becomes `1.01`. Compute exactly: the rounding must be the one of the exact decimal value.
- Print one line per item, in input order: `<description>: <amount>`. Then `subtotal: <sum of the amounts>`, `tax: <subtotal × rate / 100, rounded to cents the same way>` and `total: <subtotal + tax>`. Every amount has exactly two decimals.
- If a line is invalid, print `line <n>: invalid` to standard error, where `<n>` is the 1-based number of the line in the input (blank lines count), print nothing to standard output and exit with code 1. If the tax rate is invalid, print `error: invalid tax rate` to standard error and exit with code 2.

Example input, with argument `10`:

```
Tea; 3.50; 2; 0
Mug ;12;1;25
```

Output:

```
Tea: 7.00
Mug: 9.00
subtotal: 16.00
tax: 1.60
total: 17.60
```
