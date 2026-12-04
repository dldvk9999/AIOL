# bank-ledger

Write a command-line program that keeps account balances in a file named `ledger.txt` in the current directory. Each run performs one command; the balances must survive between runs. The file format is up to you.

- An account name is 1 to 20 characters, each a lowercase ASCII letter or a digit. An amount is a positive number with at most two decimals: digits, optionally followed by `.` and one or two digits (`10`, `0.5`, `12.34`). Balances start at 0 and are printed with exactly two decimals. Money must be exact: depositing `0.30` and withdrawing `0.10` and then `0.20` leaves exactly `0.00`.
- `deposit <account> <amount>` adds the amount and prints `<account> <new balance>`.
- `withdraw <account> <amount>` subtracts the amount and prints `<account> <new balance>`. If the balance would go below zero, it prints `error: insufficient funds` to standard error, changes nothing and exits with code 1.
- `transfer <from> <to> <amount>` moves the amount and prints `<from> <balance>` and then `<to> <balance>`. The two accounts must differ. Insufficient funds are handled as for `withdraw`.
- `balance` prints every account whose balance is not zero, sorted by name, as `<account> <balance>`, then `total <sum of all balances>`.
- Anything else (an unknown command, a wrong number of arguments, an invalid name or amount, a transfer to the same account) prints `error: invalid arguments` to standard error, changes nothing and exits with code 2.

Example, one run per line:

```
$ ledger deposit alice 10
alice 10.00
$ ledger transfer alice bob 2.50
alice 7.50
bob 2.50
$ ledger withdraw bob 3
error: insufficient funds
$ ledger balance
alice 7.50
bob 2.50
total 10.00
```
