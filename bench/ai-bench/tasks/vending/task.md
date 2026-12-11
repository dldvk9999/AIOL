# vending

Write a command-line vending machine. It reads commands from standard input, one per line, and prints a response for each.

The machine sells `A1` cola for 150, `A2` chips for 120 and `B1` gum for 65 (prices in cents). Each item starts with a stock of 2. It accepts coins of 5, 10, 25, 100 and 200 cents.

A command is a word followed by its arguments, separated by one or more spaces. Surrounding whitespace (spaces, tabs, a trailing `\r`) is ignored, and blank lines (empty or only whitespace) print nothing.

- `insert <coin>` adds the coin to the credit and prints `credit <credit>`. Anything other than an accepted coin prints `rejected <coin>` (the text as given) and leaves the credit unchanged.
- `select <code>` prints `unknown <code>` for a code that is not sold, `sold out <code>` for an item with no stock left, and `need <missing cents>` when the credit is less than the price. Otherwise the machine vends: the stock goes down by one, it prints `vend <name>` (`cola`, `chips` or `gum`), then the change line for `credit − price`, and the credit becomes 0.
- `refund` prints the change line for the whole credit, and the credit becomes 0.
- Anything else (another word, or a wrong number of arguments) prints `error: unknown command`.

The change line is `change <amount>` followed by the coins: as many 200s as possible, then 100s, 25s, 10s and 5s, each written as a space and the coin. For example `change 40 25 10 5`; for no change it is `change 0`.

When the input ends, print `stock A1=<n> A2=<n> B1=<n>` and exit with code 0.

Example input:

```
insert 100
insert 100
select A1
select C9
refund
```

Output:

```
credit 100
credit 200
vend cola
change 50 25 25
unknown C9
change 0
stock A1=1 A2=2 B1=2
```
