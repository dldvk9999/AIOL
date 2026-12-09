# interval-merge

Write a command-line program that merges time ranges read from standard input.

- Line endings (`\n` or `\r\n`) are not part of the line.
- Every non-blank line is a range `HH:MM-HH:MM` on a 24-hour clock. Surrounding spaces are ignored. Hours are `00` to `23` and minutes `00` to `59`, always two digits each; `24:00` is also allowed, as an end only. The start must be strictly before the end.
- Ranges that overlap or touch (`09:00-10:00` and `10:00-11:00`) are merged into one.
- Print the merged ranges sorted by start, one per line in the same format, then `total <H>h<MM>m` with the time they cover (`total 2h05m`, `total 0h00m`; minutes always have two digits).
- With the argument `--gaps`, print instead the gaps between consecutive merged ranges, in the same format, then the `total` line of the gaps.
- If a line is invalid, print `line <n>: invalid` to standard error (`<n>` is the 1-based line number, blank lines count), print nothing to standard output and exit with code 1. Any other argument prints `error: unknown option` to standard error and exits with code 2.

Example input:

```
13:00-14:30
09:00-10:00
09:30-11:15
```

Output:

```
09:00-11:15
13:00-14:30
total 3h45m
```
