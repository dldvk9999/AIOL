# cron-next

Write a command-line program that prints the next times a cron schedule fires.

Usage: `cron-next <schedule> <start> <count>` (exactly three arguments). For example, `cron-next "*/15 9-17 * * MON-FRI" "2026-03-06 16:50" 4` prints the next 4 times after Friday 2026-03-06 16:50.

## Schedule

The schedule is one argument with exactly five fields separated by one or more spaces (spaces before the first field and after the last are allowed):

| field | values | names |
|---|---|---|
| minute | 0-59 | |
| hour | 0-23 | |
| day of month | 1-31 | |
| month | 1-12 | `JAN`-`DEC` |
| day of week | 0-7, where 0 and 7 are both Sunday | `SUN`-`SAT` (`SUN` is 0) |

A field is a comma-separated list of one or more items. An item is one of:

- `*`: every value of the field.
- `a`: that one value.
- `a-b`: the values from `a` to `b`, inclusive; `a` must not be greater than `b`.
- `*/n`, `a-b/n` or `a/n`, with `n` at least 1: every `n`-th value of the set before the `/`, starting with its first value. `a/n` means `a-<largest value of the field>/n`. In minutes, `*/15` is 0,15,30,45, `10-30/10` is 10,20,30 and `5/20` is 5,25,45. In day of week the largest value is 7, so `1/2` is 1,3,5,7 (Monday, Wednesday, Friday, Sunday).

A value is written in decimal digits (leading zeros are fine: `05`), or, in the month and day of week fields only, as a three-letter name in any letter case (`mon`, `Mon`, `MON`). Names work anywhere a number does, also in ranges (`MON-FRI`). Every value must be within its field's range. Anything else makes the schedule invalid.

## Matching

A time matches when its minute, hour and month are in their fields and its day matches. If the day of month field and the day of week field are both something other than exactly `*` (so `*/1` and `*,5` count as other), a day matches when either of the two fields contains it. Otherwise a day matches when both fields contain it (a field that is exactly `*` contains every day).

## Start and output

`start` is one argument `YYYY-MM-DD HH:MM` (zero-padded, one space) naming a real date and time between 1900-01-01 00:00 and 2999-12-31 23:59, in the Gregorian calendar with no time zones or daylight saving time. `count` is a whole number from 1 to 1000, written in decimal digits only.

Print the first `count` times after `start` (not `start` itself) that match, one per line, as `YYYY-MM-DD HH:MM Ddd`, where `Ddd` is the day of the week: `Mon`, `Tue`, `Wed`, `Thu`, `Fri`, `Sat` or `Sun`. Only times before 3000-01-01 00:00 count: if fewer than `count` times match before then, print the ones that do and then a line `no more`. Exit with code 0. The program must finish within a second even for a schedule that never matches.

If the number of arguments is wrong, or the schedule, `start` or `count` is invalid, print a message to standard error, print nothing to standard output and exit with code 2.

## Example

```
$ cron-next "*/15 9-17 * * MON-FRI" "2026-03-06 16:50" 4
2026-03-06 17:00 Fri
2026-03-06 17:15 Fri
2026-03-06 17:30 Fri
2026-03-06 17:45 Fri
$ cron-next "0 0 13 * FRI" "2026-01-01 00:00" 3
2026-01-02 00:00 Fri
2026-01-09 00:00 Fri
2026-01-13 00:00 Tue
$ cron-next "0 12 30 2 *" "2026-01-01 00:00" 1
no more
```
