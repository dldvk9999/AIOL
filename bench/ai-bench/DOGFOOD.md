# Dogfooding notes: writing the AI-bench references in AIOL

All AIOL reference solutions were written the way an agent would write them: from the
task text and the LLM card, checking with `aiol check` and `aiol test`, and looking things up
with `aiol std search` and `aiol query`. Each friction point found that way was fixed in the
language, the standard library, the diagnostics or the card. Then the references were updated
to use the fixes.

## Round 1: the first ten tasks

| # | friction | fix |
|---|---|---|
| 1 | `io.print(...)` without `use std.io` suggested "did you mean `w`?" (a local), with an auto-fix that made it worse | E1002 "module `io` is not imported" with an auto-fix that inserts `use std.io`; did-you-mean now needs a closer match for short names |
| 2 | Tasks need `exit 2` on usage errors; there was no way to choose the exit code | `env.exit(code)`; output printed before it is kept (native flushes; Node writes pipes synchronously on Linux and macOS) |
| 3 | `12.50`-style output needed hand-written rounding and padding | `Float.to_fixed(digits)`, with the same output on native and web (JS `toFixed` semantics) |
| 4 | Stack loops (`brackets`, `rpn`) wanted `while let x = stack.pop()` | `while let pat = value { ... }` |
| 5 | Reading all of stdin meant a `read_line` loop | `io.read_all()` |
| 6 | Float money fields got warning W2002 "use Decimal", but Decimal arithmetic was not implemented | Decimal arithmetic is implemented (exact, on both backends; see round 2), and W2002 is back on. `csv-totals` now uses Decimal |
| 7 | A literal `{` in a string (`"(a[b]{c})"`) caused 10 cascading errors | one E0002 "`{` starts an interpolation that is never closed" with the auto-fix "Escape the brace" (`\{`), then normal recovery |
| 8 | `"{c}"` meant as text failed as "unknown name `c`" with no hint why | the diagnostic now explains that `{c}` inside a string inserts the value of `c` and that `\{` is a literal brace |
| 9 | A line starting with `.Variant` after an `if { }`/`match { }` expression was parsed as a method call on it | newline-`.` chaining no longer continues after block-like expressions |
| 10 | `aiol run --target node` applied the web target's limits (no `fs`) | node is a host target with no target restrictions |
| 11 | 6 of 10 references hand-rolled `c >= "0" and c <= "9"` | `Str.is_ascii_digit()` and `Str.is_ascii_letter()` (non-empty and every character matches) |
| 12 | The card said `m[k]` panics on a missing key; it is really `V?` | card fixed. The card's std section is now generated from `std/*.aiol`, and a test checks its code blocks and command list against the compiler |
| 13 | `std search` ranked badly for needs phrased in words ("read stdin", "exit code", "two decimals") | the synonym table maps words to qualified calls (`io.read_all`, `env.exit`, `Float.to_fixed`) |

## Round 2: Decimal, warnings, and six more tasks

`invoice`, `vending`, `table-format`, `interval-merge`, `bank-ledger` and `notes` were added, with
Python references, hidden cases and AIOL references written the same way.

| # | friction | fix |
|---|---|---|
| 14 | Interpolating an optional printed `none` with no warning: `"{m["b"]}"` | warning W2003 with a fix that inserts `?? <default>` |
| 15 | Money had to be `Float` | `Decimal` arithmetic: `+ - * / %`, comparisons, `round`, `to_fixed`, `parse`, JSON, `List.sum`. Exact, arbitrary precision; `/` rounds to 20 places. Int literals fit where a Decimal is expected; a Float literal gets an auto-fix to `1.5d`, and Int mixing gets `.to_decimal()`. Checked against Python's `decimal` on 3000 random operations, identical on C and JS |
| 16 | `io.print` without `use std.io` also warned W3001 "unused effect" | no effect warnings for a function whose body has errors |
| 17 | The doc comment of an `impl` block was shown as the doc of its first method | fixed in the parser |
| 18 | No way to pad a string (`table-format`, zero-padded times); `std search "pad a string"` found nothing | `Str.pad_start(width, fill)` / `pad_end`, counting code points; search synonyms (pad, align, leading zeros, width) |
| 19 | `split(" ")` gives empty pieces for runs of spaces (`vending`), and nothing splits on whitespace | `Str.words()` |
| 20 | Dropping a sign was `s.slice(1, s.char_count())` | `Str.strip_prefix(p) -> Str?` / `strip_suffix`; `rpn` and `table-format` use `s.strip_prefix("-") ?? s` |
| 21 | `Some(x)` in an expression (Rust habit) | already E1001 with an auto-fix that removes it; it fired on the first try |
| 22 | `let x = f() else { ... }` on a `Result` failed with no fix | the error now has the auto-fix "append `.ok()`" |
| 23 | Rust's `f()?.g()` lexes as optional chaining `?.` and failed as "`Result` has no method `g`" | a dedicated error with the auto-fix `(f()?).g()`; the card shows the form |
| 24 | A validated type (`type Email = Str where ...`) could not be used as a `Str` and had no `Str` methods, although the design says it reads as its base type | it now does, both ways the design says: `Email` goes where `Str` is wanted, never the reverse |
| 25 | The card listed `RelPath`, `Sql` and `Secret<T>` as if they existed; only `Url` did | `fs.RelPath` is implemented (a validated relative path; `dir.join(name)?` rejects `../x`, absolute paths, `.`/empty parts, `\`, `:` and NUL). The card now says what exists and what does not |
| 26 | A long validation rule was printed in full in every error and in the card | messages and the card show the rule only when it is short |

## What the compiler caught in the references

- `csv-totals`: `amount[item]` was used as a `Float`, but map indexing is `Float?`. The type
  checker rejected it, and `?? 0.0` fixed it. In Python the same line is a `KeyError` that only
  shows up at run time.
- `brackets`: a test string with a literal `{`. Since fix 7, this is one error with an
  auto-fix.
- `invoice` test: `Some(Item {...})` written from Rust habit. One error, one auto-fix (`aiol fix`).
- RelPath probe: `let p = f() else {...}` on a `Result` and `(RelPath.parse(d)?).join(n)` written as
  `...?.join(n)`. Both led to fixes 22 and 23.

## Cost

The AIOL references are longer than the Python ones. Counting non-blank lines and leaving out
AIOL's unit tests, the first ten tasks are 557 lines of AIOL against 319 of Python (1.75 times),
and all sixteen are 1037 against 527 (1.97 times; 1.49 times without lines that are only a closing
brace). The new tasks are relatively longer (2.3 times): `bank-ledger` is 141 lines against 47,
because Python exits from helpers with `sys.exit` and stores the file with `json.dump`, while the
AIOL version has a `Failure` enum, a result record and its own two-line file format. The extra
lines are type declarations, explicit `Result` handling, `match` arms and validation where Python
relies on exceptions. That means more output tokens per task. The benchmark will show whether
fewer failed attempts make up for it.

## Open

- `std.fs` has no directory listing, `mkdir` or delete, so a task like "notes in a folder" cannot
  be written in AIOL yet. `notes` keeps `<name>.note` files in the current directory instead.
- No `aiol` way to test a panic (`test ... panics`); `pad_start` with a two-character fill is only
  checked by hand.
- On the web target, `Decimal` keys of `Map`/`Set` compare by reference.
- Checked, and no difference found: CRLF line endings on stdin (`read_line` strips `\r` on both
  backends) and invalid UTF-8 input (the same `char_count` on native and node).
