# Dogfooding notes: writing the AI-bench references in AIOL

All ten AIOL reference solutions were written the way an agent would write them: from the
task text and the LLM card, checking with `aiol check` and `aiol test`, and looking things up
with `aiol std search` and `aiol query`. Each friction point found that way was fixed in the
language, the standard library, the diagnostics or the card. Then the references were updated
to use the fixes.

## Fixed

| # | friction | fix |
|---|---|---|
| 1 | `io.print(...)` without `use std.io` suggested "did you mean `w`?" (a local), with an auto-fix that made it worse | E1002 "module `io` is not imported" with an auto-fix that inserts `use std.io`; did-you-mean now needs a closer match for short names |
| 2 | Tasks need `exit 2` on usage errors; there was no way to choose the exit code | `env.exit(code)`; output printed before it is kept (native flushes; Node writes pipes synchronously on Linux and macOS) |
| 3 | `12.50`-style output needed hand-written rounding and padding | `Float.to_fixed(digits)`, with the same output on native and web (JS `toFixed` semantics) |
| 4 | Stack loops (`brackets`, `rpn`) wanted `while let x = stack.pop()` | `while let pat = value { ... }` |
| 5 | Reading all of stdin meant a `read_line` loop | `io.read_all()` |
| 6 | Float money fields got warning W2002 "use Decimal", but Decimal arithmetic is not implemented yet | W2002 is off until Decimal lands, because a warning with no way to act on it is noise |
| 7 | A literal `{` in a string (`"(a[b]{c})"`) caused 10 cascading errors | one E0002 "`{` starts an interpolation that is never closed" with the auto-fix "Escape the brace" (`\{`), then normal recovery |
| 8 | `"{c}"` meant as text failed as "unknown name `c`" with no hint why | the diagnostic now explains that `{c}` inside a string inserts the value of `c` and that `\{` is a literal brace |
| 9 | A line starting with `.Variant` after an `if { }`/`match { }` expression was parsed as a method call on it | newline-`.` chaining no longer continues after block-like expressions |
| 10 | `aiol run --target node` applied the web target's limits (no `fs`) | node is a host target with no target restrictions |
| 11 | 6 of 10 references hand-rolled `c >= "0" and c <= "9"` | `Str.is_ascii_digit()` and `Str.is_ascii_letter()` (non-empty and every character matches) |
| 12 | The card said `m[k]` panics on a missing key; it is really `V?` | card fixed. The card's std section is now generated from `std/*.aiol`, and a test checks its code blocks and command list against the compiler |
| 13 | `std search` ranked badly for needs phrased in words ("read stdin", "exit code", "two decimals") | the synonym table maps words to qualified calls (`io.read_all`, `env.exit`, `Float.to_fixed`) |

## What the compiler caught in the references

- `csv-totals`: `amount[item]` was used as a `Float`, but map indexing is `Float?`. The type
  checker rejected it, and `?? 0.0` fixed it. In Python the same line is a `KeyError` that only
  shows up at run time.
- `brackets`: a test string with a literal `{`. Since fix 7, this is one error with an
  auto-fix.

## Cost

The AIOL references are longer than the Python ones. Counting non-blank lines and leaving out
AIOL's unit tests, the total is 557 for AIOL against 319 for Python, about 1.7 times as many.
The extra lines are type declarations, explicit `Result` handling, `match` arms and explicit
validation where Python relies on exceptions. That means more output tokens per task. The
benchmark will show whether fewer failed attempts make up for it.

## Open

- Interpolating an optional prints `none` without any warning: `"{m["b"]}"` → `none`. It should
  probably be a warning with a `?? default` fix.
- Decimal arithmetic (see fix 6). Money is `Float` plus `to_fixed` for now.
- Checked, and no difference found: CRLF line endings on stdin (`read_line` strips `\r` on both
  backends) and invalid UTF-8 input (the same `char_count` on native and node).
