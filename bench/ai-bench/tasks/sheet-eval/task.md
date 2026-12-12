# sheet-eval

Write a command-line program that reads a small spreadsheet from standard input, evaluates every cell and prints the results.

## Input

Each line defines one cell: a cell name at the start of the line, one or more spaces, then the content (the rest of the line without leading and trailing spaces). Lines that are empty or hold only spaces are skipped.

- A cell name is one uppercase letter `A`-`Z` followed by a row number from `1` to `99` with no leading zero: `A1`, `Z99`, but not `a1`, `A0`, `A01`, `A100` or `AA1`.
- Content that starts with `=` is a formula (the text after the `=`). Any other content must be a number; content that is not a number has the value `#PARSE!`.
- A number is an optional `-`, one or more digits, and optionally a `.` followed by one to four digits: `7`, `-0.5`, `007`, `12.3456`, but not `+1`, `.5`, `1.`, `1.23456` or `1e3`.

If a line has no content, its cell name is invalid, or it defines a cell that an earlier line already defined, the input is invalid: print `error: line <n>` to **standard output**, where `<n>` is the 1-based line number (counting every line) of the first such line, and exit with code 2. Print nothing else.

## Formulas

```
expr     = term { ("+" | "-") term }
term     = factor { ("*" | "/") factor }
factor   = "-" factor | number | cell | function | "(" expr ")"
function = name "(" arg { "," arg } ")"
arg      = cell ":" cell | expr
```

- Spaces may appear between any two tokens. A number in a formula is written like a number above but without the sign (`-` is the operator).
- A `name` is `SUM`, `MIN`, `MAX` or `AVG`, in uppercase.
- `+ - * /` have the usual precedence and are left-associative: `8-2-1` is 5 and `8/2/2` is 2.
- A formula that does not match the grammar has the value `#PARSE!`: `=1+`, `=SUM()`, `=A1:B2`, `=sum(A1)`, `=2 3`, `=A100`, `=1.23456`.

## Values

A value is a number or an error. Numbers are exact decimals.

- `a + b` and `a - b` are exact. `a * b` and `a / b` are rounded to 4 decimal places, halves away from zero: `=1/3` is 0.3333, `=2/3` is 0.6667, `=0.0001*0.5` is 0.0001.
- A reference to a cell is that cell's value. A reference to a cell that no line defines is 0.
- A range `X:Y` stands for the defined cells in the rectangle with corners `X` and `Y` (given in any order), taken row by row from the top, each row from left to right. Cells that no line defines are skipped.
- `SUM` is the sum of its arguments' values (0 if there are none). `MIN` and `MAX` are the smallest and largest value, and `AVG` is the sum divided by the count, rounded like `/`. `MIN`, `MAX` and `AVG` of no values are `#VALUE!`.
- `a / 0` is `#DIV/0!`.
- A number whose absolute value is 1000000000000 (10^12) or more is `#NUM!`. This applies to every number literal, every result of `+ - * /` and every function result (not to sums inside `SUM` or `AVG` before they finish).
- An operation or function that has an error among its operands does not compute: its value is that error. When several operands are errors, the first one in the formula text wins (inside a range, the first in the order above). So `=1/0+B1` is `#DIV/0!` even if `B1` is `#NUM!`, and `=B1/0` is `#NUM!`.

## Cycles

A cell refers to the cells named in its formula, including the defined cells inside its ranges. A formula with the value `#PARSE!` refers to no cells. A cell is in a cycle when it refers to itself, directly or through other cells. Every cell in a cycle has the value `#CYCLE!`, whatever its formula. All other cells are evaluated as above; a cell that refers to a cell in a cycle gets `#CYCLE!` through the error rule unless an earlier operand is an error.

## Output

Print one line per defined cell, in input order: `<cell> <value>`. Print a number without exponent and without trailing zeros after the point, without the point if it is whole, and zero as `0` (never `-0`): `3`, `-2.5`, `0.0001`. Print an error as it is written above. Exit with code 0.

## Example

```
$ printf 'A1 10\nA2 2.5\nA3 =A1*A2+SUM(B1:B3)\nB1 =A3\nB2 =1/3\nC1 =AVG(A1:A2)\nC2 hello\n' | sheet
A1 10
A2 2.5
A3 #CYCLE!
B1 #CYCLE!
B2 0.3333
C1 6.25
C2 #PARSE!
```
