# rpn

Write a command-line program that evaluates a Reverse Polish Notation expression given as arguments, one token per argument.

- A token is an integer (optional leading `-`, then digits, e.g. `-12`) or one of the operators `+ - * / %`.
- Numbers are pushed on a stack; an operator pops `b` then `a` and pushes `a op b`. `/` is integer division truncating toward zero (`-7 / 2` is `-3`), `%` is the remainder with the sign of `a` (`-7 % 2` is `-1`).
- At the end exactly one value must remain: print it.
- Errors, printed to standard error with exit code 1 (and nothing on standard output):
  - `error: division by zero` for `/` or `%` with `b = 0`,
  - `error: unknown token <token>` for any other token,
  - `error: malformed expression` when an operator lacks operands, when no tokens are given, or when more than one value remains.
- All inputs and intermediate values stay within ±9007199254740991.

Example: `rpn 3 4 + 2 '*'` prints `14`.
