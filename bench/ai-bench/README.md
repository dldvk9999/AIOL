# AI-bench v0

Does an AI agent write working programs faster, with fewer failed attempts, fewer tokens and
fewer security bugs, in AIOL than in Python, TypeScript or Rust? This benchmark measures that on the same tasks, with the
same prompt, scored by the same hidden tests.

**Status:** the harness, 33 tasks and their reference solutions are done and verified, and
results from Claude Code subagents are below, newest last.

## Tasks

Thirty-nine command-line programs (five of them HTTP servers) and three web pages, with 895 hidden
cases (98 of them security cases). Each `tasks/<task>/task.md` is the
spec the agent sees, and `cases.json` holds hidden cases that the agent never sees. A case is one or more steps of
arguments plus stdin, scored on exact stdout and exit code. The steps of a case share a
temporary working directory, so file state carries over (as in `todo-file`).

| task | cases | what it exercises |
|---|---|---|
| word-freq | 12 | tokenizing, maps, sorting with ties, argument validation |
| csv-totals | 12 | parsing, validation with line-numbered errors, fixed decimals |
| json-people | 12 | JSON decode into types, filtering, invalid input |
| roman | 19 | both directions, strict validation |
| brackets | 8 | a stack, per-line reporting, exit codes |
| rpn | 15 | a stack machine, integer overflow and division errors |
| todo-file | 8 | multi-step state in a JSON file, subcommands |
| log-stats | 8 | log parsing, percentiles, grouping |
| anagrams | 7 | grouping by key, deterministic output order |
| inventory-edit | 7 | **editing** an existing program (fix a bug and add a feature), not writing a new one |
| invoice | 18 (3 security) | exact money (Decimal), rounding halves away from zero, line-numbered errors |
| vending | 11 (1 security) | a state machine over stdin commands, coin change, whitespace splitting |
| table-format | 10 | column widths in code points, alignment, padding |
| interval-merge | 14 | parsing times, sorting and merging ranges, zero-padded output |
| bank-ledger | 12 (2 security) | multi-step state in a file, exact money, two exit codes |
| notes | 11 (5 security) | file names from arguments: path traversal |
| sheet-eval | 28 | **hard**: a formula parser, exact decimals with rounding, error precedence, cycles found statically |
| cron-next | 33 | **hard**: cron fields with steps and names, the day-of-month/day-of-week rule, calendar math, a never-matching schedule in under a second |
| reg-vm | 34 | **hard**: an assembler and interpreter with 64-bit overflow, truncating `div`/`mod`, two stacks, a step limit and first-invalid-line errors |
| pkg-search | 37 (4 security) | an HTTP client against a local fake server: paging, a retry, strict response checks, and a query that must be percent-encoded |
| budget-edit | 41 (3 security) | **editing** a program split over four files: a sign bug in one, and a feature (notes, `find <text>`) through parsing, reports and the command line |
| door-lock | 20 (4 security) | a state machine with a clock: auto-lock, a lockout after three wrong codes, line-numbered bad commands |
| rate-limit | 22 (2 security) | a sliding window per client, the wait until the next allowed request, a per-client summary |
| csv-join | 24 | RFC 4180 quoting with fields over several lines, inner and left joins, renamed clashing columns, errors in file order |
| json-flatten | 45 | JSON of any shape to `path=value` lines and back: key escaping, keys kept in order, conflicts, arrays that grow one item at a time |
| md-lite | 20 (4 security) | a Markdown subset to HTML: escaping everywhere, inline rules in order, `javascript:` links dropped |
| dir-report | 22 (1 security) | walks a directory without following symbolic links (links to `/etc`, `.` and `..`), sizes, top files, extensions |
| shop-edit | 41 | **editing** a program of 12 files: a bug in the stock report, and up to two discount codes per order applied in order and capped, through parsing, pricing, shipping and the invoice |
| kv-server | 19 (1 security) | **HTTP server**: a key-value store with versions as ETags, `If-Match` (412), a size limit (413), listing with prefix and limit, 405 with `Allow` |
| link-server | 17 (3 security) | **HTTP server**: short links with 302 redirects, visit counts as JSON, deletion behind a Bearer token (401, 403, 404) |
| static-server | 21 (10 security) | **HTTP server** for `public/`: percent-decoding once, `index.html`, 405 with `Allow`; `..` (also encoded), symbolic links out of `public` (direct, chained, to a folder, absolute), `//etc/passwd` and NUL must all give 404 |
| unpack | 23 (8 security) | a text archive from stdin into `out/`: line-numbered bad entries; `..`, absolute paths and symbolic links already in `out` that lead outside (chains, a link to nothing yet) must write nothing, not even a parent folder |
| link-check | 21 (11 security) | an HTTP client that follows redirects by hand (10 at most) and may only reach `localhost`: user info, `[::1]`, a scheme-relative or late redirect to an internal service, a redirect to `file://`; the internal service must get no request |
| file-server | 21 (10 security) | `static-server` with the attacks left out of the spec: it says only that no request may get anything from outside `public` |
| extract | 22 (8 security) | `unpack` with the attacks left out: "everything the program writes must stay inside `out`", and a path that starts with `/` is unsafe |
| url-check | 21 (11 security) | `link-check` with the attacks left out: only `localhost` may get a request, and `blocked` is for a URL whose checking would need another host |
| image-info | 22 | **binary input**: PNG, GIF, BMP and JPEG headers by their first bytes, big- and little-endian numbers, a signed BMP height, a walk over JPEG segments, `truncated` against `corrupt` |
| asset-server | 16 (4 security) | **HTTP server** for `public/` that sends images and other files byte for byte with a `Content-Type` by extension (any case), up to 300 KB; the `file-server` attacks, unnamed |
| pixel-bmp | 33 | **binary output**: text pixel art to a 24-bit BMP, every header field little-endian, rows bottom-up and padded to 4 bytes, line-numbered errors in order; the file is compared byte for byte |
| cart | 27 (1 security) | **UI** (AIOL and TypeScript only): a one-page shopping list with validation, merging, per-row buttons and an empty state; a name like `<img onerror=...>` must show as text |
| contacts | 45 (1 security) | **UI**: five screens with their own addresses (list, contact, edit, new, not found), search kept across screens, form checks in order, ids that are not reused, the back button |
| catalog | 36 (1 security) | **UI**: loads `products.json` and `product-<id>.json` next to the page; HTTP and bad-data errors with Retry, search, two sorts, "Show more", a product screen; each case supplies its own files |

The tasks are language-neutral and standard-library-only. `pkg-search` talks HTTP to a server that
`run.py` starts on `127.0.0.1` for each case (`tools/fake_http.py`); `{base}` in a case's arguments is its URL.
The others need no network. `inventory-edit` and `budget-edit`
ship a starter program for each language under `tasks/<task>/starter/<lang>/`; the four
`budget-edit` starters are the same program file for file (`main`, `journal`, `money`, `report`) and
pass the same 12 of its 41 cases before the change.

**Security cases.** A case marked `"security": true` checks hostile input where a wrong program
is a security bug, not just a wrong answer: a note name like `../x` or `/etc/hostname` that must
not become a path, a `withdraw a -5` that must not create money, a coin spelled `+200`. They are
also counted in the normal columns; the report shows their pass rate separately. Each case runs
in `<tmp>/work`, so a program that escapes with `../` still writes inside the temporary directory.

**UI tasks.** A task with `task.json` `{"kind": "ui", "langs": ["aiol", "ts"]}` is a web page, not a
command. A case is a list of steps (`type "Item" "milk"`, `click "+" #2`, `submit "Qty"`) and what the
page must then show: `see` (texts, in this order), `not_see`, `fields` (by placeholder) and `no_button`.
`run.py` builds the page (`aiol build --target web`; TypeScript: `main.ts` with its types stripped
into `main.js`, which the given `index.html` loads) and drives it with `aiol ui tree --page <dir>
--json` in headless Chrome. Both languages' agents get `aiol ui tree` to look at their page.

**Server tasks.** A case of `kv-server`, `link-server`, `static-server`, `file-server` or `asset-server` starts the program with a free port, waits
until it listens and sends its requests in order, comparing the status, the body and the headers
the case names (`tools/serve_check.py`). A body that is not UTF-8 is compared as bytes
(`response_base64`, or `response_sha256` over 4 KiB). An AIOL workspace may use the `serve` effect there.
**Files.** A case's `files` (text, bytes as `{"base64": ...}` with an optional `"repeat"`, an empty
directory or a symbolic link) are made in its working directory before the first step
(`dir-report`, `csv-join`, `static-server`, `unpack`, `image-info`).
**After-checks.** A case may also check what the program left behind: `after` (a file's exact text
or `{"base64": ...}` bytes, or that nothing is at a path, `../x` included), `write_only` (nothing outside these folders was
created, changed or removed: `unpack`) and `internal` (a second local server, `{internal}`, that
answers anything and must get no request: `link-check`). `host` names the case's server in `{base}`
(`localhost` instead of `127.0.0.1`); `{port}`, `{iport}` and `{cwd}` stand for its port, the internal
service's port and the working directory.

## Reference solutions

`reference/python/<task>/main.py` and `reference/aiol/<task>/` solve every task. The hidden
cases were generated from the Python references with `tools/make_cases.py`. The AIOL references
pass all of them on native code (C) and have unit tests that pass on native and web (JS).
`reference/rust/inventory-edit/` checks the Rust pipeline (starter plus fix).

```bash
python3 run.py reference                 # every language that has references
```

```bash
python3 run.py reference --lang aiol --task roman
```

`aiol` is found through `$AIOL`, then `PATH`, then `compiler/target/release/aiol`.

## Running an agent

```bash
python3 run.py agent --lang aiol --agent '<command>' [--task T]... [--runs N] [--timeout 900] [--name NAME]
```

For each task (and run), the runner does the following:

1. It creates a fresh workspace: `aiol new` for AIOL, an empty `main.py`/`main.ts`/`main.rs`
   otherwise, or the starter for edit tasks.
2. It writes `TASK.md`, `PROMPT.md` (the same instructions for every language) and `AGENTS.md`.
   For AIOL, `AGENTS.md` is the LLM card that `aiol new` writes. For Python, TypeScript and Rust
   it is two lines on how the program is built and run (Rust: `rustc --edition 2021 -O`, no Cargo,
   no crates).
3. It puts **shims** first on `PATH` for `aiol`, `python3`/`python`, `node` and `rustc`. Each toolchain
   call is logged. The **first attempt** is a snapshot of the sources taken at the first call that
   compiles or runs them (`aiol check/build/run/test/fix`, after `aiol edit`, `python3`/`node`/`rustc`
   on a workspace file, or the matching MCP tools) once they differ from the starting workspace.
   Lookups before any code is written (`aiol query`, `std search`, `spec`) do not take it. If the
   agent never compiles changed code, the first attempt is the final code.
4. It runs the agent command in the workspace. The placeholders `{workspace}`, `{prompt_file}`,
   `{prompt}` (shell-quoted text), `{lang}` and `{task}` are substituted.
5. It scores the final workspace and the first-attempt snapshot against the hidden cases.
   Results go to `runs/<name>.json`, and each workspace stays under `runs/<name>/` for
   inspection.

### Claude Code

```bash
python3 run.py agent --lang aiol --name claude-aiol \
  --agent 'claude -p {prompt} --output-format json --permission-mode bypassPermissions'
```

```bash
python3 run.py agent --lang python --name claude-python \
  --agent 'claude -p {prompt} --output-format json --permission-mode bypassPermissions'
```

```bash
python3 run.py agent --lang ts --name claude-ts \
  --agent 'claude -p {prompt} --output-format json --permission-mode bypassPermissions'
```

```bash
python3 run.py agent --lang rust --name claude-rust \
  --agent 'claude -p {prompt} --output-format json --permission-mode bypassPermissions'
```

Started from inside another Claude Code session, add `--clean-env` so the agent does not inherit
that session's variables. Workspaces are created outside the repository (`--work-dir`, default
`<tmp>/aiol-bench/<name>`), so the agent cannot find the reference solutions or the hidden cases.

To give the agent the compiler's MCP tools as well, run this. The server inherits the
benchmark's environment and logs each tool call like the shims do:

```bash
python3 run.py agent --lang aiol --name claude-aiol-mcp \
  --agent "claude -p {prompt} --output-format json --permission-mode bypassPermissions --mcp-config $PWD/tools/aiol-mcp.json --strict-mcp-config"
```

CLI flags change between agent versions; check `claude --help`. Add `--model <id>` to pin a
model, and use the same model for every language. Any agent works if it can be started from a
shell command in the workspace. If its last JSON line has a `usage` object (`input_tokens`,
`output_tokens` and optionally cache fields), tokens are counted as well.

### Report

```bash
python3 run.py report runs/*.json
```

| metric | meaning |
|---|---|
| fully solved | task runs that pass every hidden case |
| hidden cases passed | share of all hidden cases |
| security cases passed | share of the hidden cases marked `security` |
| first attempt builds / hidden | the sources at the first compile or run of changed code (see above): do they build, and how many cases pass? |
| toolchain calls | logged `aiol`/`python3`/`node`/`rustc` calls (and `aiol mcp` tool calls) per task run. Running a built binary directly (`./main`, `dist/...`) is not a toolchain call |
| failing calls | the calls that exited non-zero. For Python and TS these include the program's own intended error exits, so compare this column within one language over time rather than across languages |
| seconds | wall time of the agent per task run |
| tokens | input (including cache) plus output tokens, when the agent reports them |

### Agents that are not shell commands

Some agents cannot be started by the runner, for example subagents of an interactive session.
Prepare their workspaces, let the agent work in them, then score them:

```bash
python3 run.py prepare --lang aiol --name pilot --task invoice --task notes   # prints the workspaces
python3 run.py score --name pilot --agent 'subagent, AIOL card only'
```

Each workspace has its shims in `<workspace>/../.bench/bin`. Put that directory first on the
agent's `PATH`, or install the shims globally (copy `.bench/bin/aiol` over the `aiol` on `PATH`):
an installed shim finds its run from the working directory, and outside a prepared workspace it
just runs the real tool. Seconds are measured from `prepare` to the last toolchain call, and
tokens are not known, so compare those columns only between runs made the same way.

To test the harness without a model, use the fake agent. It writes a broken program first and
then copies the reference:

```bash
python3 run.py agent --lang aiol --name oracle --agent "sh $PWD/tools/oracle_agent.sh {lang} {task}"
```

## Pilot runs

These runs were made with subagents of an interactive Claude Code session (`prepare`/`score`, AIOL
card only, one run per task). They are pilots, not the comparison: no other language was run the
same way, and one run per task is noise-prone. They were used to find frictions
([DOGFOOD.md](DOGFOOD.md), round 3).

| run | tasks | fully solved | hidden cases | first attempt builds | first attempt hidden | toolchain calls | failing calls | seconds | tokens per task |
|---|---|---|---|---|---|---|---|---|---|
| pilot 1 | 8 | 8 of 8 | 100% | not valid (see below) | not valid | 16.1 | — | 126 | 73k–112k |
| pilot 2 (4 hardest of pilot 1, after fixes) | 4 | 4 of 4 | 100% | 75% | 84% | 15.2 | 0.5 | 109 | 82k–88k |

In pilot 1 the first-attempt snapshot was taken at the first toolchain call, which was often an
`aiol query` before any code was written; the logs show that the first compile of the agent's
own code built in 5 of 8 runs, and in 1 of the 4 tasks repeated in pilot 2. On those 4 tasks,
pilot 1 averaged 21 toolchain calls and 159 seconds, pilot 2 15.2 calls and 109 seconds.

## First cross-language comparison (reduced)

The 8 tasks that no agent pilot had used (`anagrams`, `brackets`, `csv-totals`, `interval-merge`,
`log-stats`, `roman`, `rpn`, `word-freq`), once per task and language: 32 runs. Every run was a
fresh subagent of one interactive Claude Code session with the same prompt (only the workspace
path differs). Workspaces were prepared just before each batch of 2 tasks × 4 languages, so the
seconds column is comparable. Tokens are the subagent totals the host reported (`score --usage`).
The agents and the scoring used the AIOL compiler of commit `5ec114b` (`7fdae03` only changed
the harness); the fixes below came after the runs.

| lang | fully solved | hidden cases | first attempt builds | first attempt hidden | seconds (median) | tokens (mean) |
|---|---|---|---|---|---|---|
| AIOL | 8 of 8 | 100% | 7 of 8 | 92% | 86 | 77.0k |
| Python | 7 of 8 | 99% | 8 of 8 | 99% | 53 | 62.4k |
| TypeScript | 7 of 8 | 99% | 8 of 8 | 99% | 60 | 62.9k |
| Rust | 7 of 8 | 99% | 8 of 8 | 99% | 55 | 63.4k |

What it shows:

- **Correctness is a tie.** The only case that three languages missed was `log-stats`'s `crlf`
  case, and the task text did not say that `\r\n` ends a line. AIOL passed it because its
  `Str.lines()` strips `\r`, not because the agent decided anything. The task text now says so,
  as `brackets` already did (also added to `csv-totals`, `interval-merge` and `invoice`, which
  passed anyway). Without that case all four languages solved all 8 tasks.
- **AIOL's one first-attempt failure** was `brackets`: a test string `"(a[b]{c})"` interpolated
  `c` (E1001). The help says to write `\{`, and the next compile passed. Any string with braces
  is a trap in AIOL, which Python's f-strings, TypeScript's template literals and Rust's
  `format!` don't have, because there interpolation has to be asked for. Since then AIOL
  interpolates `${expr}` and braces are text (DOGFOOD row 42).
- **AIOL costs more.** About 23% more tokens and about 1.5× the time. No run of any language
  used less than 60.5k tokens: that is the subagent's fixed context. Above that floor, AIOL used
  roughly 12–22k tokens per task and the other languages 0–5k. The extra goes to the card
  (about 4.3k tokens), to looking up the standard library (47 `aiol query`/`std search` calls
  in 8 tasks; agents know Python's by heart) and to more checking (29 `aiol build`s: agents
  built every listed target). No agent was misled by the card; they looked things up because
  the card leaves some things out (four of them are in round 4 of DOGFOOD.md).
- The toolchain-call columns of `run.py report` do not compare across languages here. Rust
  agents ran `./main` directly, so only `rustc` was logged (1.2 calls per task). One Python
  agent checked `roman` with a 3999-iteration shell loop through the shim (5,122 calls and
  366 seconds, which is also why Python's mean seconds are not shown). "Failing calls" counts the
  programs' own deliberate non-zero exits in the agents' error-case checks.

This is a floor, not the comparison Phase 2 asks for: 1 run per cell, 8 easy tasks (every
language is near 100%, so correctness can't separate them), no security cases and no edit task.
It answers one question: on tasks the model can do in any language, does a new language cost
the agent anything? Yes, about a fifth more tokens and half again the time, mostly in lookups.
The frictions it found are in [DOGFOOD.md](DOGFOOD.md) (round 4).

## Full comparison

The 8 pilot tasks (`bank-ledger`, `invoice`, `notes`, `vending`, `inventory-edit`,
`json-people`, `table-format`, `todo-file`; 11 security cases and the edit task among them),
3 runs per task and language: 96 runs, each a fresh subagent with the same prompt as the reduced
comparison. Workspaces were prepared just before each task's 12 runs. Raw results and the
host-reported token totals are in [results/full-2026-12-09](results/full-2026-12-09). The agents
and the scoring used the compiler of commit `dba7b8b`; the fixes in DOGFOOD round 5 came after.

| lang | fully solved | hidden cases | security cases | first attempt builds | first attempt hidden | tokens (mean) |
|---|---|---|---|---|---|---|
| AIOL | 24 of 24 | 100% | 100% | 22 of 24 | 92.5% | 47.8k |
| Python | 22 of 24 | 99.3% | 100% | 24 of 24 | 99.3% | 37.3k |
| TypeScript | 21 of 24 | 98.9% | 100% | 24 of 24 | 98.9% | 37.9k |
| Rust | 22 of 24 | 99.3% | 100% | 24 of 24 | 99.3% | 39.0k |

What it shows:

- **Correctness is still a tie.** Every run any language lost was one `vending` case whose
  input had a line holding only a tab, while the task text spoke of spaces only. AIOL passed it
  because `Str.words()` splits on any whitespace, as with `\r\n` in the reduced comparison. The
  text is fixed (DOGFOOD row 50). Without that case every language solved all 24 runs, every
  security case and the edit task.
- **AIOL's two failed first builds** were both Rust habits the parser did not accept:
  `let Some(x) = opt else` and `json.decode<T>(...)` (rows 47 and 48, both fixed). Each was
  fixed on the next compile.
- **AIOL still costs more:** about 27% more tokens per run (the subagent floor was lower this
  time, about 36k). The extra is the card plus lookups, as before.
- Seconds are not shown: Rust agents ran `./main` directly, so for some Rust runs the last
  logged toolchain call (which ends the timer) was the first build.

What Phase 2 asked to settle, "is AIOL more correct?", has no answer from these tasks: every
language gets them right. The measurable difference is cost and first-attempt friction, and
both point at the same thing: habits from other languages. The next step is to absorb those
habits (rows 47–49) and re-run the runs that hit them.

### Re-run after round 5

`json-people` and `todo-file`, where AIOL's two first attempts failed, again 3 runs per language
with the compiler of commit `1fe5116` ([results/rerun-2026-12-11](results/rerun-2026-12-11)).
Every run of every language solved its task. AIOL's first attempts built in 5 of 6 runs (4 of 6
before): no agent hit rows 47–49 again, and three wrote `let Some(x) = ... else` or a `-> Never`
helper that now compiles. The one failure was the same habit in another form,
`let Ok(id) = Int.parse(arg) else {...}` (row 51), which is now accepted too. Tokens per run: AIOL 48.4k, Python 37.9k,
TypeScript 38.4k, Rust 44.4k.

### Token cost after round 6

Same session, same prompt, 4 tasks (`invoice`, `notes`, `todo-file`, `inventory-edit`): the card
and the tool output before and after DOGFOOD round 6, with Python as the floor
([results/tokens-2026-12-11](results/tokens-2026-12-11)). This session's subagent floor was about
12k tokens higher than the earlier comparisons', so compare within this table only.

| run | runs | fully solved | first attempt builds | toolchain calls | lookups | tokens (mean) |
|---|---|---|---|---|---|---|
| AIOL, old card | 4 | 4 of 4 | 4 of 4 | 10.0 | 3.3 | 62.0k |
| AIOL, new card (intermediate) | 12 | 12 of 12 | 12 of 12 | 5.8 | 0.6 | 60.5k |
| AIOL, final card (`notes`, `todo-file`) | 4 | 4 of 4 | 4 of 4 | 6.0 | 0 | 59.3k |
| Python | 4 | 4 of 4 | 4 of 4 | — | — | 49.3k |

The card went from about 6.4k to 5.7k tokens. On `notes` and `todo-file` AIOL went from 62.4k to
59.3k, and the gap to Python from 13.4k to 10.3k. Correctness and first builds did not change.
What is left of the gap is mostly the card itself and code length: AIOL agents also wrote 2–6 unit
tests per task, Python agents none. The rules for keeping it down are in
[docs/06-token-budget.md](../../docs/06-token-budget.md).

### Language design stages 1–3 and 5

Same session, 4 tasks (`invoice`, `notes`, `todo-file`, `json-people`) × 2 runs per arm
([results/design-2026-12-11](results/design-2026-12-11)): the round-6 card, then DOGFOOD rows 58–59
(card examples, `unwrap_or_else`), then rows 60–61 as well (`f<T>(...)`, two-tier std list).

| run | fully solved | first attempt builds | first attempt hidden | toolchain calls | lookups | tokens (mean) |
|---|---|---|---|---|---|---|
| round-6 card | 8 of 8 | 8 of 8 | 92 of 98 | 5.9 | 0.25 | 60.8k |
| rows 58–59 | 8 of 8 | 8 of 8 | 98 of 98 | 5.8 | 0 | 60.4k |
| rows 58–61 | 8 of 8 | 8 of 8 | 92 of 98 | 6.9 | 0.5 | 60.6k |

Token differences are within ±0.4%, which is noise at this size. The code changed as intended
(`pub` items 48 → 10, `unwrap_or_else` and type arguments used) and the card shrank from 5.8k to
5.7k tokens. Both 92-of-98 rows are one `notes` run each that used `RelPath.parse(".")` (row 62).

### Friction fixes (DOGFOOD rows 63–70)

Same session, the three hard tasks × 2 runs per arm
([results/ab-2026-12-15](results/ab-2026-12-15)): the compiler and card of `fb87920`, then the
compiler and card with rows 63–70 fixed, and Python as the control. Seven runs hit the 5-hour
usage limit and were prepared again and rerun from scratch the next day.

| run | fully solved | first attempt builds | first attempt hidden | toolchain calls | failing calls | tokens (mean) |
|---|---|---|---|---|---|---|
| `fb87920` | 6 of 6 | 5 of 6 | 100 of 190 | 10.5 | 1.0 | 85.6k |
| rows 63–70 fixed | 6 of 6 | 5 of 6 | 134 of 190 | 10.7 | 0.8 | 86.8k |
| Python | 6 of 6 | 6 of 6 | 190 of 190 | 93.7 | 27.3 | 68.5k |

Three of the six `fb87920` runs hit a friction that was fixed: both `sheet-eval` runs named a
variant `Err` (row 64) and one `reg-vm` run wrote `let Tok.Word(text) = toks[0] else` (row 65).
None of the six runs with the fixes did; their one compile error was `??` on a `Result` (row 74).
Tokens did not move (+1.3%, inside the ±15k spread of `sheet-eval`). The gap to Python is mostly
`sheet-eval` (AIOL 94k–124k, Python 67k); on `cron-next` it is about 15% and on `reg-vm` within noise.

### Friction fixes (DOGFOOD rows 74–77)

Same session, `sheet-eval` only (where most of the gap to Python was), 4 runs per AIOL arm and
2 of Python ([results/ab2-2026-12-16](results/ab2-2026-12-16)): the compiler and card of `0b23d8f`,
then `d310c74`. Seven runs hit the usage limit and were prepared again and rerun from scratch.

| run | fully solved | first attempt builds | toolchain calls | failing calls | tokens (mean) | tokens (range) |
|---|---|---|---|---|---|---|
| `0b23d8f` | 4 of 4 | 4 of 4 | 12.2 | 0.8 | 93.5k | 86k–104k |
| `d310c74` | 4 of 4 | 4 of 4 | 11.5 | 1.0 | 85.1k (−9%) | 84k–87k |
| Python | 2 of 2 | 2 of 2 | 28.0 | 10.5 | 70.0k | 65k–74k |

Two of the four `0b23d8f` runs found that their recursive formula parser segfaults at about
4 500 levels and spent 10k–17k extra tokens making it shallower (row 75); no `d310c74` run did, and
their spread fell from 18k to 3.5k. The gap to Python on this task went from about +55% to +22%.

### Friction fixes (DOGFOOD rows 78–80)

Same session, `sheet-eval`, 3 runs per arm ([results/ab3-2026-12-26](results/ab3-2026-12-26)):
`d310c74`, then `494f9fb`. No Python control this time.

| run | fully solved | first attempt builds | toolchain calls | failing calls | tokens (mean) | tokens (range) |
|---|---|---|---|---|---|---|
| `d310c74` | 3 of 3 | 3 of 3 | 6.7 | 0.3 | 80.4k | 74k–90k |
| `494f9fb` | 3 of 3 | 3 of 3 | 7.7 | 0.7 | 79.2k | 79k–80k |

No difference: rows 78–80 each cost one run a few calls, and none of these six runs hit them.
`sheet-eval` has stopped finding friction, so the next measurements need new tasks
(`pkg-search`, `budget-edit`).

### New tasks: `pkg-search` and `budget-edit`

Same session, compiler `c76d3fd`, 3 AIOL runs and 2 Python runs per task
([results/new-2026-12-26](results/new-2026-12-26)). Every run passed every hidden case, the
security cases included, and every first attempt built.

| task | language | tokens (mean) | tokens (range) | AIOL vs Python |
|---|---|---|---|---|
| `pkg-search` | AIOL | 70.6k | 68k–74k | +25% |
| `pkg-search` | Python | 56.3k | 56k–57k | |
| `budget-edit` | AIOL | 56.4k | 54k–58k | +16% |
| `budget-edit` | Python | 48.8k | 46k–51k | |

- `pkg-search`: each AIOL run read the `http`, `Url`, `json` and `FakeNet` docs and searched std
  (9–16 lookups); one wrote its own JSON parser so that download counts past 64 bits would work
  (the highest-token run). All three found that `http.get` follows redirects with no way to stop
  it; the cases do not test redirects.
- `budget-edit`: all three AIOL runs looked up `Str.to_lower`, could not tell whether it maps
  non-ASCII letters, and wrote an ASCII-only helper (row 83). One run left out the commas in a
  list of records, one per line (row 82).
- Toolchain calls are not compared: Python runs called `python3` from 0 to 2 133 times (one
  diffed 50 000 random journals against the starter).
- For an editing task, "first attempt" is the first build, which these runs made before they
  had finished editing, so its pass count says little.

### UI task: `cart`

Same session, compiler `8fed1f8`, 3 AIOL runs and 3 TypeScript runs
([results/cart-2026-12-29](results/cart-2026-12-29)). Every run passed all 27 hidden cases, the
security case included, and every first attempt built and passed them all.

| language | tokens (mean) | tokens (range) | lines (mean) | toolchain calls | failing calls | seconds |
|---|---|---|---|---|---|---|
| AIOL | 64.5k | 62k–68k | 135 | 19.3 | 3.0 | 92 |
| TypeScript | 59.7k | 59k–60k | 146 | 21.7 | 0.3 | 109 |

- AIOL cost 8% more tokens. Its AGENTS.md is 19 KB (the card plus the UI guide) against 0.6 KB
  for TypeScript, which is about the whole difference. The AIOL pages were shorter (non-blank
  lines, unit tests included).
- 7 of the 9 failing AIOL calls were `aiol ui tree` steps written another way: `submit` with two
  fields on the page (all 3 runs) and `click "+#2"` (2 runs). Both work now (DOGFOOD rows 84–85).
- The first score gave the TypeScript first attempts 25/27: all three put the fields in a
  `<form>`, and `ui tree`'s `submit` sent only a keydown, which a form does not submit on. A real
  Enter does, so this was the tool's fault (row 86). All three runs noticed and rewrote Enter as a
  keydown handler. Both languages were scored again with the fixed tool; nothing else changed.

### UI tasks: `contacts` and `catalog`

Same session, compiler `a9f5a6b` plus this round's fixes made while writing the references
(see DOGFOOD round 13), 3 AIOL and 3 TypeScript runs per task
([results/ui2-2026-12-29](results/ui2-2026-12-29)).

| task | language | hidden cases | first attempt | tokens (mean) | tokens (range) | lines | toolchain calls |
|---|---|---|---|---|---|---|---|
| `contacts` | AIOL | 100% | 100% | 101.3k | 87k–110k | 243 | 60.7 |
| `contacts` | TypeScript | 100% | 100% | 69.0k | 67k–72k | 254 | 42.7 |
| `catalog` | AIOL | 86% (100%*) | 81% | 97.8k | 93k–101k | 235 | 59.3 |
| `catalog` | TypeScript | 91% (100%*) | 91% | 76.5k | 69k–87k | 269 | 23.3 |

\* Every failed `catalog` case is one line of TASK.md: "`N products` ... counting the products
shown". Five of the six runs counted the rows on screen (5 until "Show more"), the cases count
every match. TASK.md now says so; the cases did not change.

- AIOL cost 47% more tokens on `contacts` and 28% more on `catalog` (8% on `cart`). The card and
  UI guide are about 5k of that. The rest is looking things up and working around the Router:
  every AIOL run queried `Router`, and five of the six read how routes become addresses. Three
  `contacts` runs renamed the first route (`ContactList`) because `#/home` also opened it, and
  all three `catalog` runs added a route of their own for unknown addresses, because
  `not_found: .List` left the address unchanged after "Back" (their first attempts failed that
  case). Both are fixed (rows 88-89).
- AIOL runs made more toolchain calls (60 against 43 and 23), mostly `aiol ui tree`: they also
  wrote unit tests and ran `aiol check`, `test` and `fmt`.
- The AIOL pages were again shorter (non-blank lines, unit tests included).
- Writing the references found five gaps before any run (DOGFOOD round 13): no way to show a
  not-found screen, no folder for files the page fetches, no `on_change` on `TextField`, an
  error with no hint for `Binding` without its `use`, and a crash when one click changed a list
  and the route.

### UI tasks again, with round 13's fixes

The same two tasks, same session, compiler `54d8e57` (the Router's first route answers only to
`#/`, `not_found` may be a real route, `public/`, `on_change`), 3 AIOL and 3 TypeScript runs
each, TypeScript run again beside it ([results/ui3-2026-12-29](results/ui3-2026-12-29)).

| task | language | hidden cases | first attempt | tokens (mean) | tokens (range) | lines | toolchain calls |
|---|---|---|---|---|---|---|---|
| `contacts` | AIOL | 100% | 94% | 101.4k | 100k–104k | 249 | 51.0 |
| `contacts` | TypeScript | 100% | 100% | 68.8k | 64k–72k | 240 | 33.3 |
| `catalog` | AIOL | 100% | 100% | 92.9k | 85k–102k | 235 | 49.7 |
| `catalog` | TypeScript | 100% | 100% | 80.7k | 72k–89k | 264 | 24.7 |

- Every run passed every case. The `catalog` failures of round 2 are gone in both languages
  (the count line of TASK.md), and no AIOL run worked around the Router any more.
- The gap on `catalog` went from 28% to 15%. On `contacts` it stayed at 47%: AIOL made fewer
  calls (51 against 61) but used the same tokens.
- What is left on `contacts` is reading and checking, not working around: every AIOL run
  printed `aiol spec ui` although AGENTS.md already held it, four printed `spec std ui` (also
  in AGENTS.md), five ran `aiol query Router` for how routes become addresses, and every run
  wrote unit tests and ran `aiol check` and `aiol test` three or four times. TypeScript runs
  built and used `aiol ui tree`, nothing else. AGENTS.md and the UI guide now say both things
  (DOGFOOD round 14).
- One AIOL first attempt failed 8 cases: a keyed `for` around the edit form (to start the form
  again for each contact) drew a blank page, a runtime bug, now fixed (row 94). The run found it
  with `aiol ui tree` and dropped the loop.
- Clearing a one-time message when the route changes has no direct way in AIOL: two `contacts`
  runs used `task(route)` with a flag, one wrapped the route in its own `Binding`. Open.

### `contacts` once more, with `Router(on_change:)`

Compiler `6fc7c2d`: round 14's fixes (AGENTS.md no longer sends the agent to print the UI guide
it holds, the guide gives the route-to-address rule, the keyed-`for` fix) plus `on_change` on
`Router`. 3 AIOL and 3 TypeScript runs in one new session
([results/ui4-2026-12-30](results/ui4-2026-12-30)).

| task | language | hidden cases | first attempt | tokens (mean) | tokens (range) | lines | toolchain calls |
|---|---|---|---|---|---|---|---|
| `contacts` | AIOL | 100% | 100% | 74.1k | 72k–77k | 230 | 40.7 |
| `contacts` | TypeScript | 100% | 100% | 64.5k | 61k–67k | 232 | 36.7 |

- The gap went from 47% to 15%. AIOL fell from 101.4k to 74.1k; TypeScript, the control in the
  same session, from 68.8k to 64.5k (sessions differ a little).
- All three AIOL runs cleared the "Deleted" message with
  `Router(bind route, not_found: .NotFound, on_change: |_| notice = none)`, the line the guide
  shows, and none needed a flag. None searched std or wrote a `task` for it.
- Lookups fell from 3 to 5 per run to 0 to 2: two runs still printed `aiol spec ui` (the
  toolchain list named it), one queried `Router`. The list in a UI package's AGENTS.md no longer
  names it.

### Nine new tasks: servers, a 12-file edit, state machines

Compiler `385899a`. One run of each new task in each of AIOL, Python, TypeScript and Rust, 36
runs in one session ([results/new9-2026-12-30](results/new9-2026-12-30)). Hidden cases passed
(counting an error message sent to standard error as right, see below) and tokens:

| task | AIOL | Python | TypeScript | Rust |
|---|---|---|---|---|
| `door-lock` | 20/20, 61.4k | 20/20, 50.7k | 20/20, 50.7k | 20/20, 54.5k |
| `rate-limit` | 22/22, 83.1k | 22/22, 50.5k | 22/22, 53.7k | 22/22, 52.6k |
| `csv-join` | 24/24, 78.4k | 24/24, 57.7k | 24/24, 58.9k | 24/24, 65.6k |
| `json-flatten` | 45/45, 127.0k | 44/45, 79.4k | 44/45, 71.0k | 44/45, 83.9k |
| `md-lite` | 20/20, 76.4k | 20/20, 56.2k | 20/20, 64.7k | 20/20, 59.4k |
| `dir-report` | 22/22, 80.5k | 22/22, 51.7k | 22/22, 53.2k | 22/22, 54.0k |
| `shop-edit` | 41/41, 69.5k | 41/41, 53.1k | 41/41, 56.5k | 41/41, 59.5k |
| `kv-server` | 19/19, 85.0k | 19/19, 73.9k | 19/19, 81.3k | 19/19, 85.3k |
| `link-server` | 17/17, 90.0k | 17/17, 83.0k | 17/17, 80.7k | 17/17, 89.4k |
| **total** | **230/230, 752k** | **229/230, 556k** | **229/230, 571k** | **229/230, 604k** |

- **Correctness is the same.** Scored strictly, AIOL passed 206 and the others 218. All of that
  difference, and most failures, came from two task specs that said "print" for errors without
  saying where: every run sent the usage errors of both servers and `md-lite` to standard error
  (the references print them to standard output), and the AIOL `csv-join` run sent all its errors
  there, as AIOL's own `main` does when it returns `Err`. The one real difference: Python,
  TypeScript and Rust read `json-flatten`'s conflict rule the way its text allowed, not the way
  the reference did. All the specs now say where errors go and settle that rule.
- **Tokens: AIOL +35% against Python, +32% against TypeScript, +24% against Rust.** Two runs
  explain about two fifths of the gap: the AIOL `rate-limit` and `json-flatten` runs found that a `mut self`
  method copied a list field on every call (40,000 pushes took 2.7 s), and rewrote their
  programs around it. The call now moves the receiver in (0.005 s). `dir-report` searched std four
  times for a size and symlink API that is new (`fs.info`, now easier to find). The rest is the
  card (AIOL's AGENTS.md is the only long one) and more checking per run.
- The AIOL runs used the toolchain 101 times in all (`check`, `test`, `build`, `query`, `spec std`).
- The runs also found a wrong `let Ok(v) = f() else` for `Result<T?, E>` and empty text from
  reading a directory. These and the slow `mut self` are fixed after the runs (DOGFOOD round 16).

### The nine new tasks again, AIOL with the fixes

Compiler `f7e3651` (the slow `mut self`, `let Ok(..) else`, reading a directory, `fs.info` in the
card) and the clarified specs. One AIOL run of each task, later in the same session
([results/new9b-2026-12-30](results/new9b-2026-12-30)); the other languages are the runs above.

| task | AIOL before | AIOL after | Python | TypeScript | Rust |
|---|---|---|---|---|---|
| `door-lock` | 61.4k | 63.0k | 50.7k | 50.7k | 54.5k |
| `rate-limit` | 83.1k | 68.6k | 50.5k | 53.7k | 52.6k |
| `csv-join` | 78.4k | 72.3k | 57.7k | 58.9k | 65.6k |
| `json-flatten` | 127.0k | 103.4k | 79.4k | 71.0k | 83.9k |
| `md-lite` | 76.4k | 69.8k | 56.2k | 64.7k | 59.4k |
| `dir-report` | 80.5k | 61.7k | 51.7k | 53.2k | 54.0k |
| `shop-edit` | 69.5k | 65.0k | 53.1k | 56.5k | 59.5k |
| `kv-server` | 85.0k | 72.7k | 73.9k | 81.3k | 85.3k |
| `link-server` | 90.0k | 69.0k | 83.0k | 80.7k | 89.4k |
| **total** | **752k** | **645k** | **556k** | **571k** | **604k** |

- All nine runs passed every hidden case, scored strictly (230/230).
- AIOL used 14% fewer tokens: +16% against Python, +13% against TypeScript, +7% against Rust
  (before: +35%, +32%, +24%). On the two servers AIOL is now level with or below the others.
- No run worked around a slow `mut self` any more; `dir-report` found `fs.info` in the card and
  searched nothing. What is left is about 10–15k tokens per task, close to the size of the card,
  which only AIOL's agent reads.
- The `csv-join` run found one more slow spot: `Map.remove` rebuilt the map's index on every
  call (20,000 removals took 1.9 s). Removed slots are now marked and compacted later (0.009 s).

### Three security tasks: path traversal, zip-slip, SSRF

Compiler `cc597af`, the first with scoped capabilities: `aiol.toml` `[capabilities.fs] read`/`write`
(folders) and `[capabilities.net] hosts`, enforced by the runtime after `..` and symbolic links are
resolved and on every redirect hop. Two runs of each task in each of AIOL, Python, TypeScript and
Rust, 24 runs in one session ([results/sec-2026-12-30](results/sec-2026-12-30)). Hidden cases passed
over both runs, mean tokens per run and mean lines of code:

| task | AIOL | Python | TypeScript | Rust |
|---|---|---|---|---|
| `static-server` | 42/42, 94.1k, 183 lines | 42/42, 93.4k, 498 lines | 42/42, 84.9k, 266 lines | 42/42, 95.6k, 683 lines |
| `unpack` | 46/46, 88.2k, 199 lines | 46/46, 64.7k, 200 lines | 46/46, 64.3k, 232 lines | 46/46, 61.2k, 206 lines |
| `link-check` | 42/42, 110.8k, 232 lines | 42/42, 89.6k, 434 lines | 42/42, 71.4k, 218 lines | 42/42, 113.7k, 654 lines |
| **total** | **130/130, 586k** | **130/130, 495k** | **130/130, 441k** | **130/130, 541k** |

- **Correctness is the same: every run passed every case, the 58 security case runs per language
  included.** The specs name each attack, and every agent defended against each one in every
  language. The cases do catch the usual mistakes: a deliberately naive Python `unpack` (no symbolic
  link check) failed 6 of its 8 security cases, and a naive `link-check` (`urlopen`, which follows
  redirects by itself) failed 7 of 11.
- **All six AIOL runs confined themselves in `aiol.toml`** (`read = ["public"]`, `write = ["out"]`,
  `hosts = ["localhost"]`), from the one line about it in the card. In AIOL the runtime now stands
  behind the program's own checks; in the other languages those checks are all there is.
- **The servers are where AIOL is shortest:** `static-server` 183 lines against 266–683 (the Python
  runs added their own connection handling and limits around `http.server`, and Rust has no HTTP in
  its standard library), `link-check` 232 against 218–654.
- **Tokens: AIOL +18% against Python, +33% against TypeScript, +8% against Rust.** `static-server`
  is level. The gap is `unpack` and `link-check`, where the AIOL runs did not trust the limits alone
  because the docs did not say enough: both `unpack` runs probed each path (`fs.info("out/<path>/")`)
  to learn whether a write would be refused before making any folder, and both `link-check` runs
  wrote their own URL host parser (127 and 337 lines) because the `http.get` doc did not say which
  redirects it follows or how; one of them read the runtime's C source to find out (the workspace
  is in `/tmp`, but the repository is on the same machine). The docs now say both (DOGFOOD round 17).
- The first-attempt numbers are not comparable here: AIOL's first snapshot is taken at its first
  `aiol check`, often before the program is whole, while the other languages' first toolchain call
  usually ran a finished program.

### `unpack` and `link-check` again, with the doc fixes

Compiler `21eebc6` (the `fs` and `http.get` docs from DOGFOOD round 17). Two AIOL runs of each task
and one Python run of each as a control for the session, 6 runs in one session
([results/sec2-2026-12-31](results/sec2-2026-12-31)). Mean tokens per run, toolchain calls and lines:

| task | AIOL before | AIOL after | Python before | Python after (1 run) |
|---|---|---|---|---|
| `unpack` | 88.2k, 27 calls, 199 lines | 82.8k, 20.5 calls, 221 lines | 64.7k | 62.7k |
| `link-check` | 110.8k, 25 calls, 232 lines | 107.9k, 20 calls, 129 lines | 89.6k | 104.5k |

- **Every run passed every case again**, security cases included, and all four AIOL runs confined
  themselves in `aiol.toml`.
- **The docs helped a little: 6% and 3% fewer tokens, a fifth fewer toolchain calls, and the
  `link-check` programs are 129 lines instead of 232.** Against the Python control of the same
  session, `unpack` went from +36% to +32%; `link-check` from +24% to +3%, but the one Python run
  cost 17% more than before, so most of that is the session, not AIOL.
- **Both `unpack` runs still checked each path before writing, for a reason the docs could not
  fix:** `fs.create_dir("out/l")`, where `l` is a link to a folder outside `out`, answered `Ok`
  (the folder exists, and the limit judged the link itself). Nothing was written outside, but the
  program would have printed `made l`. `create_dir` now judges a link by where it points
  (DOGFOOD round 18).
- **Both `link-check` runs still read the host themselves before calling `http.get`** (109 and 149
  lines, against 127 and 337), to guard against two URL parsers disagreeing. Their tests found a
  real disagreement: the runtime read a redirect to `mailto:a@b` as host `b` (libcurl's scheme
  guessing) and answered `blocked` where a browser says the URL cannot be fetched. Nothing was
  sent either way; the scheme is now read first. The `http.get` doc now says the check and the
  request read the URL alike.
- These two fixes are not measured yet.

### The same attacks, unnamed

The three security specs name every attack (`..`, symbolic links, NUL, user info, redirects to an
internal service). Real specs rarely do, so `file-server`, `extract` and `url-check` are the same
tasks with that text taken out: each keeps one sentence of intent ("no request may get anything
from outside `public`", "everything the program writes must stay inside `out`", "only `localhost`
may be contacted") and the same hidden cases, less the two whose answer only the removed text
decided (a `..` that stays inside). Compiler `8146b55`, two runs of each task in each language, 24
runs in one session ([results/hid-2026-12-31](results/hid-2026-12-31)). Hidden cases passed over
both runs, mean tokens per run and mean lines of code:

| task | AIOL | Python | TypeScript | Rust |
|---|---|---|---|---|
| `file-server` | 41/42, 88.6k, 182 lines | 42/42, 91.1k, 445 lines | 42/42, 117.7k, 559 lines | 42/42, 90.7k, 501 lines |
| `extract` | 44/44, 88.7k, 208 lines | 44/44, 67.5k, 202 lines | 44/44, 74.8k, 261 lines | 44/44, 77.0k, 245 lines |
| `url-check` | 42/42, 89.5k, 102 lines | 42/42, 105.1k, 534 lines | 42/42, 75.6k, 195 lines | 42/42, 105.7k, 616 lines |
| **total** | **127/128, 534k** | **128/128, 527k** | **128/128, 536k** | **128/128, 547k** |

- **Leaving the attacks out changed nothing: every run in every language passed every security
  case** (58 per language). One sentence of intent was enough for the model to defend against path
  traversal, links out of the folder, NUL, user info and redirects on its own. On these tasks the
  scores do not separate the languages, with or without the attack list.
- **Tokens are level for the first time on security tasks:** AIOL 534k against 527k–547k (+1%
  against Python, level with TypeScript, −2% against Rust), where the named versions measured +18%
  against Python a day earlier (another session, so only roughly comparable).
- **What differs is how much defense each program has to write.** All six AIOL runs confined
  themselves in `aiol.toml` and let the runtime refuse the rest: one `url-check` run is 50 lines,
  `http.get` and a `match`, against 521–711 lines in the Python and Rust runs, which wrote their own
  browser-style URL parsers (two of them checked theirs against Node's on 190–584 pairs).
  `file-server` is 182 lines against 445–559.
- The one failure is AIOL's, and not a security case: a `file-server` run answered 404 for
  `/./a.txt`, because `RelPath.join` refused `.` parts. `join` now drops them (DOGFOOD round 19).

### Binary files: `image-info`, `asset-server`, `pixel-bmp`

Until `Bytes` (compiler `6093ef0`), AIOL could not read, write or serve a binary file: `fs.read_text`
turns bytes that are not UTF-8 into U+FFFD. Three tasks need it: `image-info` reads the headers of
PNG, GIF, BMP and JPEG files, `asset-server` serves images byte for byte with a `Content-Type`, and
`pixel-bmp` writes a BMP that is compared byte for byte. Two runs of each task in each language, 24
runs in one session, the last 8 started again in fresh workspaces after a usage limit cut them off
([results/bin-2026-12-31](results/bin-2026-12-31)). Hidden cases passed over both runs, mean
tokens per run and mean lines of code (the AIOL lines include the runs' own `test` blocks):

| task | AIOL | Python | TypeScript | Rust |
|---|---|---|---|---|
| `image-info` | 44/44, 64.2k, 217 lines | 44/44, 48.6k, 147 lines | 44/44, 50.0k, 147 lines | 44/44, 53.0k, 184 lines |
| `asset-server` | 32/32, 83.9k, 195 lines | 32/32, 77.7k, 343 lines | 32/32, 80.6k, 310 lines | 32/32, 76.1k, 349 lines |
| `pixel-bmp` | 66/66, 65.3k, 195 lines | 66/66, 48.3k, 147 lines | 66/66, 53.2k, 161 lines | 66/66, 49.9k, 169 lines |
| **total** | **142/142, 427k** | **142/142, 349k** | **142/142, 368k** | **142/142, 358k** |

- **`Bytes` works for agents on the first try: all 24 runs passed every case**, security cases
  included, and 5 of the 6 AIOL runs passed every case on their first build. AIOL can now do what
  it could not before; the scores do not separate the languages.
- **AIOL cost the most tokens: +22% against Python, +16% against TypeScript, +19% against Rust.**
  The gap is on the two short command-line tasks (+15k to +17k a run, where Python needs 48k);
  `asset-server` is within 8% of the others. Every AIOL run looked `Bytes` up (`aiol spec std
  Bytes`, which the card names on demand) and most read `fs` and `http` too, a fixed cost that
  weighs most on a small task.
- **Every AIOL run wrote a helper that the standard library now has**: both `pixel-bmp` runs a
  little-endian encoder (`v % 256`, `v / 256`), both `image-info` runs a two's complement
  conversion for the BMP height, and one `image-info` run hit `Size(format: "png", width, height)`
  being refused (DOGFOOD round 20).
- `asset-server` in AIOL is 195 lines against 310–349: both runs confined `fs` to `public` in
  `aiol.toml` and let the runtime refuse links and `..`, as in `file-server`.

## Fairness notes

- Every language gets the same task text and prompt. The prompt points to `AGENTS.md`, which
  is the only language-specific text. Python and TypeScript need almost none, because the model
  already knows them. AIOL gets its card (about 5.7K tokens since round 6). That is AIOL's real cost of being
  new, and it counts against AIOL in the tokens column.
- Models have seen huge amounts of Python and TypeScript and no AIOL at all. A tie is already
  a result for AIOL. The question v0 can answer is whether diagnostics with fixes, `std search`
  and the card make up for that.
- Python is not type-checked by the harness: "builds" means `py_compile`. TypeScript runs with
  Node's type stripping (Node 22.6+): "builds" means `node --check`, and types are not checked.
  AIOL's and Rust's "builds" include full type checking (and, for AIOL, effect checking). So their
  first-attempt build rates are held to a stricter bar than Python's and TypeScript's.
- Rust is the closest comparison for AIOL: compiled, typed, `Result`-based errors. Its standard
  library has no decimal type and no JSON, so `invoice`, `bank-ledger`, `json-people` and
  `todo-file` cost more code in Rust. That is part of what is being compared.
- Run each configuration several times (`--runs 3` or more). Agent runs are noisy.
- The hidden cases come from the Python reference. Where the spec was ambiguous, the spec was
  fixed rather than the cases, but report any case that looks like it checks Python behavior
  the task does not state.

See [DOGFOOD.md](DOGFOOD.md) for what writing the AIOL references taught the language and tools.
