# roman

Write a command-line program that converts between integers and Roman numerals.

- It takes exactly one argument. Without exactly one argument, print `usage: roman <number|numeral>` to standard error and exit with code 2.
- If the argument is a decimal integer from 1 to 3999 (digits only, no sign), print its Roman numeral in canonical form (`I V X L C D M`, subtractive pairs `IV IX XL XC CD CM`, e.g. `1994` → `MCMXCIV`).
- If the argument is an uppercase Roman numeral in canonical form, print its value (e.g. `MCMXCIV` → `1994`).
- Anything else — numbers outside 1..3999, `0`, non-canonical numerals such as `IIII`, `VX` or `IC`, lowercase numerals, other text — prints `error: invalid input` to standard error and exits with code 1.
