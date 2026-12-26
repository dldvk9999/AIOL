# budget-edit (change an existing program spread over several files)

This workspace already contains a working budget program, split into several source files. Read it first and change it; do not rewrite it from scratch.

The program reads a journal from standard input and prints one report: `main balance`, `main monthly` or `main top <n>`. A journal line is `<YYYY-MM-DD> <category> <amount>`, with fields separated by spaces or tabs; blank lines and lines starting with `#` are skipped. The code has the exact rules and messages.

Make two changes:

1. **Bug:** an amount between -1 and 0 prints without its minus sign: a total of `-0.50` prints as `0.50`. Every report must print a negative amount with its `-` (`-0.50`, `-0.05`); zero is still `0.00`.
2. **Feature:** a line may now have a note after the amount: the remaining fields, joined by single spaces (`2026-03-01 food -4.20 lunch  with   Kim` has the note `lunch with Kim`). A line with fewer than three fields is still an error, with the same message. `balance`, `monthly` and `top` ignore notes and print what they printed before.

   Add a command `find <text>`. It prints each entry whose note contains `<text>`, ignoring the case of ASCII letters, in input order, as `<date> <category> <amount> <note>`, and then `total <amount>`, the sum of the amounts it printed. If no note matches, it prints `no entries`. `<text>` is plain text, not a pattern. A missing, empty or extra argument is a usage error, and the usage line becomes `usage: main balance | monthly | top <n> | find <text>`.

Everything else must keep working exactly as before, including the existing error messages and exit codes.

## Example

Input:

```
2026-03-01 food -4.20 lunch with Kim
2026-03-02 food -0.30 Lunch tip
2026-03-02 salary 100
```

`main find lunch` prints:

```
2026-03-01 food -4.20 lunch with Kim
2026-03-02 food -0.30 Lunch tip
total -4.50
```
