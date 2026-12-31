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
| 21 | `Some(x)` in an expression (Rust habit) | already E1001 with an auto-fix that removes it; it fired on the first try (round 3 accepts `Some(x)`) |
| 22 | `let x = f() else { ... }` on a `Result` failed with no fix | the error now has the auto-fix "append `.ok()`" |
| 23 | Rust's `f()?.g()` lexes as optional chaining `?.` and failed as "`Result` has no method `g`" | a dedicated error with the auto-fix `(f()?).g()`; the card shows the form |
| 24 | A validated type (`type Email = Str where ...`) could not be used as a `Str` and had no `Str` methods, although the design says it reads as its base type | it now does, both ways the design says: `Email` goes where `Str` is wanted, never the reverse |
| 25 | The card listed `RelPath`, `Sql` and `Secret<T>` as if they existed; only `Url` did | `fs.RelPath` is implemented (a validated relative path; `dir.join(name)?` rejects `../x`, absolute paths, `.`/empty parts, `\`, `:` and NUL). The card now says what exists and what does not |
| 26 | A long validation rule was printed in full in every error and in the card | messages and the card show the rule only when it is short |

## Round 3: the first agent pilot

Fresh subagents of an interactive Claude Code session solved 8 AIOL tasks with only the card
(`AGENTS.md`) and the toolchain (`run.py prepare`/`score`). All 8 were fully solved, but their logs
and reports showed where they stumbled. The pilot's "first attempt" column was not valid: agents
ran `aiol query` or `aiol spec` before writing code, which snapshotted the template. The harness
now snapshots at the first compile or run of changed code.

| # | friction | fix |
|---|---|---|
| 27 | `Some(x)` in an expression, in 4 of 8 runs, although E1001 had an auto-fix | `Some(x)` is accepted: it makes a `T?` like the plain value does |
| 28 | `return`/`break`/`continue` as a match arm: 5 errors in one run | allowed as arms; `aiol fmt` keeps them bare |
| 29 | A local named like a function of the same file (`let total = total(xs)`): 8 errors in one run, and `aiol explain E1006` only talked about locals | the rule is in the card's golden rules, the explanation and the help text |
| 30 | Rust raw strings `r#"..."#` caused a cascade of E0001/E0002/E0011 | one E0016 with a fix to `r"..."` or `r"""..."""` |
| 31 | `json.decode` let an `Int` field take `30.0`, `1e1` and `2.5e1`; native also took `020` and `20.`, which the web target rejected. One agent wrote its own JSON parser to be strict | both runtimes follow the JSON number grammar with the same messages, and an `Int` field takes only an integer literal |
| 32 | No way to turn a character into its code point or back | `Str.code_points()` and `Str.from_code_point(cp) -> Str?` |
| 33 | `aiol check --target all` checked `web` although `aiol.toml` did not list it, and E3104's help said to remove `web` from a list it was not in (3 runs) | `all` means the package's `[targets] build`; the help says why the target was checked |
| 34 | `aiol query Decimal` found nothing (2 runs) | a built-in type lists its methods with their first doc line; declared types list theirs too |
| 35 | `env.exit` returned `()`, so it could not end a `let ... else` | it returns `Never` |
| 36 | The card did not say: that `args()[0]` is the program, that `print` adds a newline, what `main` returning `Err` does, the escapes, raw strings with quotes, which characters `trim` removes, that `sorted_by` is stable and takes tuple keys, how Decimal rounds, where `aiol build` writes, that `aiol run --` eats the first `--` | the card and the std doc comments say it |
| 37 | Round 2's open items: no directory operations, no way to test a panic | `fs.is_dir`, `list_dir`, `create_dir`, `remove` (tested on both backends in `tests/host`); `expect panics(|| f())` in tests |

### Pilot 2: the four tasks with the most friction, after the fixes

`json-people`, `bank-ledger`, `invoice` and `todo-file` were run again the same way, now with
the corrected first-attempt snapshot. Again all four were fully solved. Three of the four
passed every hidden case with the first code they compiled: `aiol check` was clean the first
time. In pilot 1 the same three had 1 to 11 errors on the first compile, and the `json-people`
agent wrote its own JSON parser. `todo-file` failed its first build on two new frictions, both
fixed below. With them fixed, its first attempt compiles as written and passes 8 of 8.

| # | friction | fix |
|---|---|---|
| 38 | A line `.Success(...)` after `let updated = Store {...}` was read as a method call on the line above | a newline followed by `.` and a capitalized name always starts a new expression (methods and fields are snake_case) |
| 39 | A name in a variant pattern on an optional field (`Success(lines, store)` with `store: Store?`) matched only a present value: E2003 non-exhaustive, and `store` was a `Store` | a name inside a variant, tuple or `Ok`/`Err` pattern binds the whole `T?`, as in Rust and Swift. Only a top-level name unwraps (`if let x = opt`, `match opt { none => 0, x => x }`) |
| 40 | `Map.get`'s doc said `m[key]` panics, the card said it is `V?` (the card is right) | doc fixed |
| 41 | Not in the card: whether `json.decode` needs `@derive(Json)`, how it treats missing, `null` and unknown keys, and that `Decimal` has no size limit | `json.decode`'s doc and one card line state the rules; the card's Decimal line says "exact, any size" |

## Round 4: the first cross-language comparison

The 8 tasks no pilot had used, once per language (see the README's comparison section). The AIOL
agents solved all 8. Their logs and reports showed these frictions.

| # | friction | fix |
|---|---|---|
| 42 | `"(a[b]{c})"` in a test interpolated `c`: E1001, the only AIOL first attempt that failed | interpolation is now `${expr}`; `{` and `}` are plain text. `"{x}"` with a local `x` (the Rust/Python habit) gets W2004 with a fix to `${x}`. Every `.aiol` file, the card and the docs were migrated with a script |
| 43 | `aiol --version` was an unknown option (2 runs); only `aiol version` worked | `--version` and `-V` print the version |
| 44 | On the native target, `io.read_all` kept invalid UTF-8, and `chars()`/`code_points()` decoded it by the first byte only, so `"ab\xffcd ab"` lost `cd`. Node replaced the bad byte with U+FFFD, so the backends disagreed | text from stdin, files, arguments, environment, directory names and HTTP bodies is decoded the way Node does (every ill-formed sequence becomes U+FFFD); a driver test pipes the same bad bytes through both backends |
| 45 | Not in the card: how `Int` `/` and `%` round (one agent reimplemented truncation with absolute values), how `main` shows an error value, whether `slice` counts characters or bytes | one card line each |
| 46 | `log-stats` checked `\r\n` input that its text did not mention; Python, TypeScript and Rust failed it and AIOL passed only because `lines()` strips `\r` | the task says line endings are not part of the line, as `brackets` did (also in `csv-totals`, `interval-merge`, `invoice`) |

## Round 5: the full comparison

The 8 pilot tasks, 3 runs per task and language (see the README's full comparison section). The
AIOL agents solved all 24 runs; 2 first attempts did not build. Their logs and reports showed:

| # | friction | fix |
|---|---|---|
| 47 | `let Some(city) = args.get(1) else {...}` (Rust habit): E0010 "expected `=`, found `(`" plus knock-on E1001/W2001. Two runs, `json-people` and `todo-file`, one of the two failed first builds each | `let Some(p) = e else {...}` is accepted and means `let p = e else {...}` (the formatter writes the short form); it still needs the `else` block. Conformance test on both backends |
| 48 | `json.decode<Store>(text)` (Rust/TS habit) read as `json.decode < Store > (text)`: "comparison operators cannot be chained" and three knock-on errors | the parser recognises `f<T>(...)`, reports one E0010 "AIOL has no explicit type arguments" with the fix (annotate the variable), and reads the call as `f(...)` so nothing else breaks. The card shows `let people: List<Person> = json.decode(text)?` |
| 49 | Not in the card: whether a helper that always calls `env.exit` may be declared `-> Never` (three runs guessed; one hit E2001 when its `()` helper ended a `let ... else`) | one card line with a `fn usage() -> Never` example |
| 50 | `vending` checked a line holding only a tab as blank, but its text said only "spaces". Python, TypeScript and Rust failed it in 7 of 9 runs; AIOL passed because `Str.words()` splits on any whitespace | the task says surrounding whitespace (spaces, tabs, a trailing `\r`) is ignored and blank means empty or only whitespace |
| 51 | Re-run: `let Ok(id) = Int.parse(arg) else {...}` (the `Result` form of row 47): E0010 and two knock-on errors, 1 of 6 re-run first attempts | `let Ok(p) = e else {...}` is accepted and means `let p = e.ok() else {...}` (the fix the agent wrote itself); one card line, conformance test on both backends |

## Round 6: token cost

AIOL runs cost ~27% more tokens than the other languages at equal correctness (round 5). A
same-session A/B on `invoice`, `notes`, `todo-file` and `inventory-edit` (old card, new card,
Python as the floor) looked at where the extra goes. The rules that came out of it are in
[docs/06-token-budget.md](../../docs/06-token-budget.md); the results are in the README.

| # | friction | fix |
|---|---|---|
| 52 | The card an agent reads described `view`/UI, `scope`/`spawn`, `actor`, `@target`, `ensures` and `sql`, none of which this compiler implements (~600 tokens), and its header still called the implemented `RelPath` unimplemented | planned features sit between `planned:begin`/`planned:end` in `llm-card.md` and are left out of `aiol spec` and `AGENTS.md`; one line lists them. A test fails if they leak back |
| 53 | The toolchain was listed twice (AGENTS.md header and the card's last section), with `aiol mcp`, `lsp` and `ui tree` that a shell agent never runs | one Toolchain section; golden rule 12 says `aiol check` (run/test/build check too) instead of `aiol check --json` + `aiol test` |
| 54 | `aiol check --json` and the query commands printed indented JSON: 2.7 times the tokens of the text diagnostics for the same errors | `--json` is compact, one diagnostic per line; the card points agents to the text form |
| 55 | Agents looked up what the card already showed (3.3 lookups per run), most often `fs.write_text` (does it add a newline?) and "print without newline" | the std list ends with "this is all of std"; `fs.write_text` and `io.print` say what they do with newlines; `std search` shows 5 hits instead of 8. Lookups fell to 0–0.6 per run |
| 56 | Plain `aiol build` (as the intermediate card suggested) failed on the windows target without zig in 5 of 12 runs | the card shows `aiol build --target <t>` again |
| 57 | The card still showed `"{opt ?? 0}"` from before `${}` interpolation (row 42) | `"${opt ?? 0}"` |
| 58 | 12 of 16 runs wrote `match r { Ok(x) => x  Err(e) => fail(...) }` (4 lines) two or three times each to unwrap a `Result` or exit | `Result.unwrap_or_else(f)`; the card shows it with a `-> Never` helper. Conformance test on both backends. `Err(e) =>` arms fell from 11 to 6 in 8 runs |
| 59 | The card's complete program made every function and type `pub` with a doc comment, and agents copied it (48 `pub` items in 8 runs); field shorthand `User { id, name }` was implemented but used in 0 of 20 runs | the example's internals are private and the card shows the shorthand. `pub` items fell to 9–10 |
| 60 | Supersedes row 48: `json.decode<List<Person>>(text)` is the habit agents bring, and the error only sent them to a longer form | generic functions take explicit type arguments `f<T>(...)` (user decision 2026-12-11). The wrong count, or type arguments on a function that is not generic, is E2016. Conformance test on both backends |
| 61 | `http`, `time`, `rand`, `storage`, `Url` and `FakeNet` were used in none of 36 programs but took about 150 tokens of every card | the card lists them in one "Also in std" line and `aiol spec std <name>` prints one module or type (`aiol_query::ON_DEMAND`) |
| 62 | `RelPath.parse(".")` as the base for a file in the current directory is `Err` (`.` is not a part a `RelPath` allows); two `notes` runs failed 6 hidden cases on the first attempt | the card shows `RelPath.parse("${name}.txt")?` for the current directory and says `.` is not a `RelPath` |

## Round 7: three hard tasks

`sheet-eval`, `cron-next` and `reg-vm` were added so that correctness could differ between
languages. Their Python and AIOL references were written independently and agree on all 95 hidden
cases. Then 36 runs (Python, TypeScript, Rust and three AIOL cards, 2 runs of each task) solved
every case: the agents wrote their own reference implementations and fuzzed against them. The hard
tasks split tokens and time, not correctness (results in `results/hard-2026-12-12`). Rows 63 to 70
were fixed afterwards and measured in round 8.

| # | friction | fix |
|---|---|---|
| 63 | A method named `expect` (a keyword): E0015, and then every later method of the `impl` failed with "`self` must be the first parameter" (reference, 1 run) | a method in an `impl`, `interface` or `actor` may be named by a keyword (`fn expect(mut self, ...)`, called as `p.expect(...)`), as fields may; a function named by a keyword is one E0015 and parsing goes on under its name. Conformance test on both backends |
| 64 | A user enum with a variant `Err` (`enum Val { Num(n: Decimal)  Err(code: Str) }`): `Err(code)` in a `match` on a `Val` was taken as `Result`'s `Err` (E2022 and E2003), in 2 of 18 AIOL runs | a bare `Ok`/`Err` pattern is the enum's own variant when the scrutinee is an enum that has one, and `Result`'s otherwise. Conformance test |
| 65 | `let Num(a) = v else` and `let Some(Cell(to)) = x else` (Rust's let-else): "expected `=`, found `(`", with no word that only plain names work (reference) | `let PATTERN = value else { ... }` takes any variant pattern (`let Num(a) = v else`, `let Some(Cell(to)) = x else`, `let .Empty = c else`, `let Err(e) = r else`); the parser lowers it to a `match` and the formatter prints it as written. Without `else` it is one E0010 that says why. Conformance test |
| 66 | An unknown local `to` got the did-you-mean `io` (a module) as an auto-applicable fix (reference) | a module is still suggested for an unknown name, but no longer as an auto-applicable fix |
| 67 | `-9223372036854775808` does not lex (E0003); reg-vm runs wrote `-9223372036854775807 - 1` | `-9223372036854775808` lexes after a `-` (the parser folds it); alone it is still E0003. The web target stays limited to 2^53 |
| 68 | Changing a list inside a `mut` record or parameter copies the whole list: two `sheet-eval` runs took 35 to 41 s on the largest sheet until they moved the list into a local | the native backend now takes the list out of its container while it changes (the slot holds unit, `lower.rs` `take`), and clears temporaries that read a container after their one use, so `s.cells.push(x)` and `s.cells[i] = s.cells[i] * 2` change it in place: 3×20 000 changes went from 2.1 s to 0.005 s. A call that changes two places still copies them. The web target still copies per change. Conformance tests (`places.aiol`) |
| 69 | `Decimal` `/` keeps 20 places, so `(a / b).round(4)` is not exact for every divisor; three runs wrote an exact correction | `a.div_round(b, places)` divides and rounds once, half away from zero, on both backends; the card's Decimal rule names it. Conformance test with a quotient that `(a / b).round(4)` gets wrong |
| 70 | Rust habits with no fix: `let mut x` ("`mut` is a keyword"), `x as f64` (a parse error), `Vec`, `i64`, `String`, `Option` (unknown type) | each is one error with a fix, and checking goes on with the AIOL meaning: `let mut x` → `var x`; `&x`, `&mut x`, `&str`, `&self` → the `&` is dropped (so `&mut self` reads as `mut self`); `x as f64` → `x.to_float()` (an integer cast is removed, manual fix); `Vec`, `HashMap`, `HashSet`, `String`, `str`, `bool`, `f64`, the integer types → `List`, `Map`, `Set`, `Str`, `Bool`, `Float`, `Int`; `Option<T>` → `T?`; `Box<T>` → `T`. `aiol fix` turned a Rust-style test program into one that runs. The card's toolchain line says so |
| 71 | The card's helper `fn usage() -> Never uses io, env { io.eprint(USAGE); env.exit(2) }` does not compile: `;` does not separate statements | the card describes the helper in words |
| 72 | Harness: `node --check` on Node 22.23 does not strip types, so a TypeScript file with `type X = ...` counted as not building | `run.py` strips types with `module.stripTypeScriptTypes` and checks the result |
| 73 | Card A/B on the three hard tasks (same session, 6 runs per card, all solved): the card's complete program had two `test` blocks and the `aiol new` template one, and runs wrote and ran tests before the program worked. Without them (D2) tokens fell 5%, first builds went from 3/6 to 5/6. A card written as differences from Rust with a short-signature std (stage 6, 5.97k to 4.38k tokens) fell 7%, first builds 5/6, failing calls per run 1.8 to 0.7 | both adopted: tests out of the card's example and the templates; the card is a Rust → AIOL table plus rules Rust does not have; the std section is generated in the short form (T10) |

## Round 8: the friction fixes, measured

The hard tasks again, 2 runs each, with the compiler and card before and after rows 63–70 and
Python as the control (`results/ab-2026-12-15`, see the README). Every run solved every case.
Three of the six runs before the fixes hit rows 64 and 65; none after. Tokens did not change.
Rows 74 to 77 are what the agents reported next, fixed afterwards.

| # | friction | fix |
|---|---|---|
| 74 | `Decimal.parse(s) ?? 0d`: the error says the left side is a `Result`, but its fix is "Remove `?? ...`", which leaves a `Result` (1 run) | `??` on a `Result` is its own E2001 with an auto-applicable fix to `.unwrap_or(...)` (parenthesized when the left side is not simple), and checking goes on with the `Ok` type. `rust_habits` test |
| 75 | A recursive formula parser segfaults on the native target at about 4 000–8 000 levels (nested parentheses or a long `+` chain), with no message. Two `sheet-eval` runs found it; one spent about 30k tokens rewriting without recursion | a native program runs on a thread with a 1 GiB stack (reserved, not committed; `aiol_run_main` in `aiol_pal.c`), so about 5 000 000 levels of a simple recursion work; past that, a guard region turns the segfault into `panic: stack overflow: the recursion is too deep` (exit 101) on Linux and macOS. Windows gets the same stack. Cross-compiled with zig for Windows, macOS and musl. The web target keeps Node's stack |
| 76 | "A local name is used once per function": three runs were unsure whether it covers loop variables in separate loops, other branches or `match` arm bindings, and used new names to be safe | the checker only refuses a name that is still in scope; the card now says so ("separate loops, branches and `match` arms may reuse a name") and E1006 says "already a local in scope here" |
| 77 | `Int` overflow panics and std has no checked or wrapping arithmetic, and the card does not say how large a `Decimal` gets; `reg-vm` runs wrote their own overflow checks and one `sheet-eval` run used scaled `Int` to be safe | `Int.checked_add`/`checked_sub`/`checked_mul`/`checked_div` return `Int?` (as in Rust; on the web, outside ±2^53 is `none`), listed in the generated std section; the card says `Decimal` has no size limit. Conformance test on both backends |

## Round 9: rows 74–77, measured on `sheet-eval`

4 runs before and after rows 74–77, Python as the control (`results/ab2-2026-12-16`). Every run
solved every case. Tokens fell 9% (93.5k to 85.1k), mostly because no run had to work around a
stack overflow. Rows 78 to 80 are what the runs hit next, fixed afterwards.

| # | friction | fix |
|---|---|---|
| 78 | `var left = self.term() else { ... }`: "expected newline or `}` after statement, found `else`", then a follow-on E2001; the run rewrote it as `let` plus `var` (1 run) | `var x = opt else { ... }` unwraps an optional into a variable, as `let` does (same checks, shared `else_value` in the checker); the formatter keeps it; rule 7 of the card says so. Conformance test on both backends, diagnostics test |
| 79 | `const LIMIT: Int = 1000000000000` then `v.abs() >= LIMIT` with a `Decimal` `v`: "cannot compare `Decimal` with `Int`". The card says Int literals fit where a Decimal is expected, and the run read that as covering an `Int` constant (1 run) | comparing an `Int` with a `Decimal` is E2013 with an auto-applicable `.to_decimal()` on the `Int` side, as `+ - *` already had. Diagnostics test |
| 80 | The card does not say that `Decimal.to_str` keeps the scale (`2.50`, `7.5000`); two runs looked it up or wrote their own formatter | `Decimal.normalize()` drops trailing zeros (`2.50` → `2.5`, `7.000` → `7`) on both backends; the card's Decimal rule says a value shows the decimals it has and names `normalize`. Conformance test |

## Round 10: rows 78–80, measured, and two new tasks

3 runs of `sheet-eval` before and after rows 78–80 (`results/ab3-2026-12-26`): every run solved
every case, tokens the same (80.4k, 79.2k). Writing the references of the two new tasks,
`pkg-search` (an HTTP client) and `budget-edit` (a four-file edit), found one more.

| # | friction | fix |
|---|---|---|
| 81 | `url"${base}/search?q=${q}"` with `base` from `Url.parse` percent-encoded the base too (`http%3A%2F%2F...`), so there was no way to put a query on a base URL from the command line except string concatenation, which loses the encoding of `q` | a `Url` value at the very start of `url"..."` goes in as it is; everywhere else (and every `Str`) is still encoded, so `url"http://x/?next=${base}"` encodes it. The card's `Url` line says so. Conformance test on both backends |

## Round 11: the two new tasks, measured

3 AIOL and 2 Python runs of `pkg-search` and `budget-edit` (`results/new-2026-12-26`, see the
README): every run passed every case. AIOL cost 25% more tokens on `pkg-search` and 16% more on
`budget-edit`.

| # | friction | fix |
|---|---|---|
| 82 | A list of records written one per line without commas: "expected `]` or `,`, found identifier `Entry`", then a follow-on "expected newline or `}` after statement" (1 run; type fields may go without commas, list elements may not) | a name, literal or bracket after a complete list element is one E0010, "expected `,` between list elements", with an auto-applicable fix that inserts the `,`; parsing goes on as if it were there. Diagnostics test |
| 83 | `Str.to_lower` said only "Lowercase copy". All three `budget-edit` runs looked it up, could not tell whether it maps `É`, and wrote an ASCII-only helper. It also differed between targets: the C runtime maps Latin-1, Latin Extended-A, Greek and Cyrillic one character for one, the JS runtime used `toLowerCase` (`ß` → `SS` in `to_upper`) | `Str.to_ascii_lower` and `to_ascii_upper` (as in Rust) map only `A`-`Z`/`a`-`z`; `to_lower`/`to_upper` say which letters they map, and the JS runtime now uses the C table, so both targets agree. Conformance test on both backends |

Open: `http.get` follows redirects and std has no way to see a 3xx (3 runs noticed; no case
tests it). A `downloads` count past 64 bits is a JSON decode error for an `Int` field.

## Round 12: the UI task, measured

3 AIOL and 3 TypeScript runs of `cart` (`results/cart-2026-12-29`, see the README): every run
passed every case. AIOL cost 8% more tokens, about the size of its card and UI guide.

| # | friction | fix |
|---|---|---|
| 84 | `aiol ui tree --do '...; submit'` on a page with two fields: "2 widgets match TextField ...; add #n" (all 3 AIOL runs; each retried with `submit "Item"`) | `submit` with no target presses Enter in the field that has the focus, which is the one typed into last; with no focused field it still takes the only one. The card and the MCP tool say so. UI tree test |
| 85 | `click "+#2"`, the `#n` inside the quotes: "no "+#2" on the screen" (2 AIOL runs) | when no widget has that text and the text ends in `#n`, it is read as `"+" #2`. A step that matches several widgets now ends with an example, `add #n after it, as in "+" #2` |
| 86 | `submit` sent only a keydown. Enter in a form field submits the form in a browser, but not from a script's keydown, so all 3 TypeScript first attempts (fields in a `<form>`) did nothing on `submit` and scored 25/27; each run rewrote Enter as its own keydown handler | `submit` sends keydown and keyup and, unless the keydown was cancelled, submits the field's form the way a browser does (the form has a submit button, or this is its only text field). The 3 first attempts score 27/27 |
| 87 | A long name with no spaces ran past the right edge at 480px and the page scrolled sideways (1 AIOL run noticed; `Text` could not break a word) | `Text` breaks a word that does not fit (`overflow-wrap: anywhere`); the UI tree test checks that such a word stays inside the window |

Open: the tree printer squeezes runs of spaces in texts (2 TypeScript runs could not check a
name with repeated spaces) and cuts long texts with `…` (the JSON has them whole).

## Round 13: two more UI tasks

Writing the `contacts` and `catalog` references, before any run:

- The Router sent an unknown address back to the current route, so a "Not found" screen could
  not be written. `Router(bind route, not_found: .NotFound)` now selects that route and keeps the
  address as typed.
- A web build had no place for files the page fetches. `public/` is copied into the build as it
  is (`public/data.json` is served as `data.json`); `aiol ui tree` and the dev server serve it.
  A window app with a `public/` folder is refused with a clear message for now.
- `TextField` had no way to react to typing (resetting "Show more" when the search changes):
  `on_change: |text| ...`, called once the state holds the new text.
- `Binding<Str>` without `use std.ui.{Binding}` was "unknown type `Binding`". An unknown type
  that another module exports now says where it is, with a fix that adds it to the file's
  `use std.ui.{...}`. `bind x` where `x` is already a `Binding` parameter says to pass it on
  without `bind`, with a fix.
- One click that changed a list and the route crashed the page ("insertBefore ... not a child").
  A view that may wait (it calls a closure, so it became async) awaited its own parameters while
  drawing, and the region it drew into was replaced meanwhile. Drawing code (regions, list items,
  content blocks, parameter values) no longer waits, and a view that resumes after its part of
  the page went away draws nothing. UI tree test.

3 AIOL and 3 TypeScript runs of each (`results/ui2-2026-12-29`, see the README). Every
`contacts` run passed every case; every failed `catalog` case was one ambiguous line of TASK.md.

| # | friction | fix |
|---|---|---|
| 88 | The first route also answered to its own name: with `Home` first, `#/home` opened it instead of "Not found" (3 `contacts` runs renamed it `ContactList` or `AllContacts`) | the first variant without fields is `#/` only. An `Int` in an address must be written plainly (`#/contact/01` names no route) |
| 89 | `not_found: .List` (unknown addresses show the list) kept the address on every visit to the list, so after "Back" the address still named the product and the browser's back skipped a screen (all 3 `catalog` runs; their first attempts failed that case, then each added a route of its own) | the address is kept only while it names no route; once the app navigates, the address follows the route again. UI tree test |
| 90 | `aiol ui tree --do 'back'` from the first page left the app, and the tool waited until "the browser did not finish in 99s" (2 `catalog` runs, 3 calls) | the step fails at once: "there is no page before this one: the app started here" |
| 91 | `Text` collapsed runs of spaces, and AIOL has no CSS to change it (5 runs noted it; names are "shown exactly as saved") | `Text` shows its string as it is, spaces and line breaks included; `ui tree` reports a text with the spaces the page shows |
| 92 | A long name in a `Button` next to a `Text` in a `Row` squeezed the text to 0 px wide (1 run noticed, and stacked them instead) | a `Button` breaks a label that does not fit; `ui tree` warns that it wrapped |
| 93 | `aiol explain task`, `aiol explain view`: "unknown code"; `aiol query task`: "did you mean `List.last`" | `explain` with a word says it takes a code and where to read instead; `query` with a keyword points to `aiol spec ui` or `aiol spec` |

Open: a window app does not carry `public/` yet.

## Round 14: the same UI tasks again

3 AIOL and 3 TypeScript runs of `contacts` and `catalog` with round 13's fixes
(`results/ui3-2026-12-29`, see the README). Every run passed every case.

| # | friction | fix |
|---|---|---|
| 94 | A keyed `for` around a view that reads a parameter before drawing (`state name = start_name`) and may wait drew nothing: the edit page was blank (1 `contacts` run, its first attempt failed 8 cases; it dropped the loop) | the view drew into the list item's fragment after the item had moved onto the page. A late draw now goes next to its marker wherever it is; a marker off the page still means that part went away. UI tree test |
| 95 | `Item(id) => for k in [id] key k { ... }`: "expected an expression, found `for`" (found while reproducing 94) | a match arm may start with `for`, `while` or `loop`, as it may with `return`; `aiol fmt` adds the braces |
| 96 | A UI package's AGENTS.md said `aiol spec ui` "read it before writing a view" above the same text (every AIOL run printed it again, four also `spec std ui`, which it includes) | AGENTS.md says the UI section is all of `aiol spec ui` and `spec std ui` |
| 97 | How a route becomes an address was only in `aiol query Router` (5 of 6 runs queried it, 4 also searched std for "route address") | the UI guide gives the rule (`EditItem(id: 2)` is `#/edit-item/2`) and says a page's `state` starts again when its route changes |
| 98 | "two items in a `for` have the same key" gave no way out (1 `catalog` run keyed rows by id and its own test data repeated an id) | the message shows the position as a key: `for (i, x) in xs.enumerate() key i` |

Open: no direct way to run code when the route changes (2 `contacts` runs cleared "Deleted
<name>" with `task(route)` and a flag, 1 wrapped the route in its own `Binding`). `aiol ui tree`
runs time ahead, so "Loading…" and `Retry` after a failure cannot be seen (both languages noted it).

## Round 15: `contacts` with `on_change`

Fixes for round 14's open items, then 3 AIOL and 3 TypeScript `contacts` runs
(`results/ui4-2026-12-30`, see the README). Every run passed every case at the first attempt,
and the token gap went from 47% to 15%.

| # | friction | fix |
|---|---|---|
| 99 | No direct way to act on every change of route (round 14: 2 runs used `task(route)` and a flag, 1 wrapped the route in a `Binding`) | `Router(bind route, on_change: \|r\| ...)` runs after each change of route, by code or by the address. It leaves alone what the same click set, so `on_change: \|_\| notice = none` keeps a message set together with the navigation. All 3 runs used it as shown |
| 100 | `aiol ui tree` runs time ahead, so the loading screen, a failed request and `Retry` could not be seen (both languages, round 14) | steps `offline` (fetches fail), `hold` (fetches wait) and `online`; as the first steps, `offline` and `hold` cover the page's first fetches. Held requests are reported |
| 101 | Two runs still printed `aiol spec ui`: the toolchain list in AGENTS.md named it | a UI package's AGENTS.md leaves that line out (the guide follows in the same file) |

## Round 16: nine more tasks (30 command-line tasks)

Writing the AIOL references for nine new tasks (two HTTP servers, a 12-file edit, state machines,
a directory walk), then one AIOL, Python, TypeScript and Rust run of each (`results/new9-2026-12-30`,
see the README). Rows 102–110 came from writing the references, rows 111–114 from the runs.

| # | friction | fix |
|---|---|---|
| 102 | `{ ...x, f: 1 }` without the type name was a parse bail that cascaded into unrelated errors | a checker error with an auto-fix that inserts the name (`Lock { ...x, f: 1 }`) |
| 103 | A closure could not take a tuple apart (`\|(i, x)\|`, `\|acc, (k, v)\|`) | tuple patterns in closure parameters |
| 104 | No way to make a list of n copies | `List.repeat(item:, count:)`, written in AIOL |
| 105 | No JSON value of any shape (`json-flatten`); the JS runtime also put integer-like object keys first | `json.Value` (`Null`, `Bool`, `Int`, `Float`, `Str`, `Array`, `Object`) on both backends, keys kept in order |
| 106 | No "index of the first match" | `List.position(pred) -> Int?` |
| 107 | No HTTP server API | `http.listen(port)`, `server.next()`, `server.reply(Reply { ... })` under the `serve` effect (native only; the web target says why) |
| 108 | `"a" or "b" =>` between patterns parsed as nonsense | one error with the fix "Replace `or` with `\|`" |
| 109 | `aiol spec std <module>` printed signatures without their doc comments | it prints the module's behavior from the doc comments |
| 110 | No file size and no way to see a symbolic link without following it (`dir-report`) | `fs.info(path) -> Result<Info, Error>` with `Kind` `File`/`Dir`/`Link`/`Other` and `size` |
| 111 | A `mut self` method copied every list or map field it changed, on every call: 40,000 pushes took 2.7 s. Two runs (`rate-limit`, `json-flatten`) found it with large inputs and rewrote their programs around it (83k and 127k tokens against 51–84k for the other languages) | the call moves the receiver (and `mut` arguments) in instead of sharing it: 0.005 s |
| 112 | `let Ok(v) = f() else { ... }` took the else branch for `Ok(none)` when `f` returns `Result<T?, E>` (it was rewritten to `f().ok()`). Found by the `kv-server` run | `let Ok(..) =` is a refutable pattern like any other |
| 113 | Two functions of the same name with different parameter counts crashed the checker (found while adding a conformance test) | E1007 as for any other duplicate |
| 114 | `fs.read_text` of a directory gave empty text on Linux (`csv-join` run) | an error (`Is a directory`) |
| 115 | `Map.remove` (and `Set.remove`) moved every later entry and dropped the hash index, so the next lookup rebuilt it: 20,000 removals took 1.9 s. Found by the second `csv-join` run, which avoided `remove` | a removed slot is marked and the map is compacted once half its slots are removed (insertion order kept): 0.009 s |

The second AIOL round with rows 111–114 fixed (`results/new9b-2026-12-30`): every case passed and
tokens fell from 752k to 645k (+16% against Python, was +35%).

Two task specs were at fault, not the languages: they said "print" for error messages without saying
where. Every run sent the usage errors of the two servers and `md-lite` to standard error, and the
AIOL `csv-join` run sent all its errors there (AIOL's `main` returning `Err` prints to standard
error). Python, TypeScript and Rust also read `json-flatten`'s conflict rule the other way. The
specs now say both.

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

- `pad_start` with a two-character fill is only checked by hand.
- On the web target, `Decimal` keys of `Map`/`Set` compare by reference.
- Checked, and no difference found: CRLF line endings on stdin (`read_line` strips `\r` on both
  backends). Invalid UTF-8 input had the same `char_count` on both, but not the same characters
  (row 44, fixed).

## Round 17: scoped capabilities and three security tasks

Designing three tasks where a wrong program is a security bug (`static-server`, `unpack`,
`link-check`), then two AIOL, Python, TypeScript and Rust runs of each (`results/sec-2026-12-30`,
see the README). Rows 116–119 came from designing the tasks and writing the references, rows
120–121 from the runs.

| # | friction | fix |
|---|---|---|
| 116 | A program could not be confined: `allow = ["fs"]` let it reach every file and `net` every host, so one bug in a path check, or one redirect, was enough | `[capabilities.fs] read`/`write` (folders) and `[capabilities.net] hosts` in `aiol.toml`. Both runtimes resolve `.`, `..` and symbolic links the way the system will before comparing, and answer `Denied`. One line in the card (budget 5000 → 5100) |
| 117 | `http.get` let libcurl follow redirects anywhere, `file://` included | the runtime follows redirects itself, one hop at a time, and checks each hop's scheme (http, https only) and host with libcurl's own URL parser before sending anything; `http.Error.Denied(host)` is new |
| 118 | No percent-decoding (the `static-server` reference) | `Url.decode(text)`: UTF-8, invalid bytes become U+FFFD, a `%` without two hex digits stays |
| 119 | A NUL inside a path cut it short at the system call: `a.txt\0.png` opened `a.txt` | `Denied` on both backends |
| 120 | Both `unpack` runs could not tell from the docs whether a refused `create_dir` or `write_text` had changed anything, so they probed every path with `fs.info("out/<path>/")` first (85k and 92k tokens against 59–67k) | the docs of `fs.Error` and `create_dir` say it: a call the limits refuse changed nothing, and `create_dir` checks every folder it would make first |
| 121 | Neither `link-check` run could tell from the docs which redirects `http.get` follows, how it resolves `Location` or what happens after 10. Both wrote their own URL host parser (127 and 337 lines), and one read the runtime's C source (106k and 116k tokens against 67–119k) | the `http.get` doc lists the statuses, the resolution, the limit, the schemes and when `Denied` comes |

Every one of the 24 runs passed every case, security cases included: with each attack named in the
spec, no language's agent missed one. The difference the limits make is what stands behind the
program's own checks, not today's scores.

## Round 18: the security tasks again

Two AIOL runs each of `unpack` and `link-check` with the round 17 docs, and one Python run of each
as a control (`results/sec2-2026-12-31`, see the README). All 6 runs passed every case. AIOL tokens
fell 6% and 3%; the runs' own tests found the two gaps below.

| # | friction | fix |
|---|---|---|
| 122 | `fs.create_dir("out/l")` answered `Ok` when `l` was a link to a folder outside `out`: the limit judged the link itself, and the folder it named already existed. Both `unpack` runs had to check each path with `fs.info`/`fs.exists`/`fs.list_dir` before writing to print `skipped` (88k and 78k tokens against 63k) | `create_dir` judges a link at the end of the path by where it points, on both backends, and its doc says so; the conformance test covers it |
| 123 | The C runtime read a redirect `Location: mailto:a@b` with libcurl's scheme guessing, as host `b`, and answered `Denied(host: "b")` where a browser says the URL cannot be fetched; `localhost:8000/x` was fetched as `http` | the scheme is read first, as a browser does: anything but `http` or `https` is `Network("only http and https URLs can be fetched")`, like the JS backend |
| 124 | Both `link-check` runs still parsed the host themselves before `http.get` (109 and 149 lines), unsure whether the check and the request read the URL the same way | the `http.get` doc says they do, so the program needs no host parsing of its own |

## Round 19: the security tasks with the attacks left out

`file-server`, `extract` and `url-check`: the three security tasks with one sentence of intent in
place of the list of attacks, two runs in each of AIOL, Python, TypeScript and Rust
(`results/hid-2026-12-31`, see the README). Every run passed every security case; the AIOL runs'
reports gave the rows below.

| # | friction | fix |
|---|---|---|
| 125 | `RelPath.join` refused a `.` part, so a `file-server` run that joined the request path onto `public` answered 404 for `/./a.txt` (its one failed case) | `join` drops the `.` parts of its argument (`dir.join("./a")` is `dir/a`, `dir.join(".")` is `dir`); empty and `..` parts are still `Err` |
| 126 | `[capabilities.net] hosts = ["localhost"]` let `localhost.` through (the trailing dot was dropped before comparing), and the request then failed in DNS: `error` where the spec, like a browser, calls it another name. Both `url-check` runs had to special-case it | a host must match a listed name exactly, apart from case: `localhost.` is `Denied` unless it is listed |
| 127 | On Linux, `fs.create_dir("out/x\\y")` also made `out/x`: the C runtime split on `\` on every system | `\` separates folders only on Windows |
| 128 | `Url.parse` refuses user info with two `@`; `fs.read_text` turns bytes that are not UTF-8 into U+FFFD, so a file server cannot send a binary file as it is; `serve` takes one connection at a time | not fixed: none was in a case. A `Bytes` type is the real fix for the second |

## Round 20: `Bytes` and three binary-file tasks

`Bytes` (immutable; `b[i]`, `+`, `slice`, `uint_be`/`uint_le`, `fs.read_bytes`/`write_bytes`,
`http.Response.body_bytes`, `Reply.body_bytes`, base64 in JSON) closes row 128's second item. Then
`image-info`, `asset-server` and `pixel-bmp`, two runs in each of AIOL, Python, TypeScript and Rust
(`results/bin-2026-12-31`, see the README): every run passed every case, AIOL at +22% tokens
against Python. Writing the references and reading the AIOL runs gave the rows below.

| # | friction | fix |
|---|---|---|
| 129 | `Found.Size(format: "png", width, height)` was refused (positional after named) in one `image-info` run and in the reference, though a record literal takes `{ width }` | after a named argument, a bare name that is a parameter's name is that parameter, in function calls and variant constructors; any other bare name still gets E2006, which now says there is no such parameter |
| 130 | Both `pixel-bmp` runs wrote a little-endian encoder (`out.push(v % 256)`, `v = v / 256`) and built the file through `List<Int>` and `Bytes.from_list` (a `Result`) | `Bytes.from_uint_le(value, size)` and `from_uint_be`: `"BM".to_bytes() + Bytes.from_uint_le(size, 4) + ...` |
| 131 | Both `image-info` runs converted the BMP width and height to signed by hand (`if u >= 2147483648 { u - 4294967296 }`) | `int_le(at, size)` and `int_be`, the two's complement readers |
| 132 | `xs.extend(ys)` (Rust) on a list listed every method but not the way to do it | E1010 on `extend`/`append`/`concat` of a list says `xs += ys` |
| 133 | All 6 AIOL runs ran `aiol spec std Bytes`, since the card only names it | kept on demand: 3 of 39 tasks use it, so the lookup (about one tool call where it is needed) costs less than ~150 card tokens on every task. `aiol spec std Bytes` now prints the methods' doc comments, as a module's do |
