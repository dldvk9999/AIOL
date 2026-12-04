# AI-bench v0

Does an AI agent write working programs faster, with fewer failed attempts and fewer tokens,
in AIOL than in Python or TypeScript? This benchmark measures that on the same tasks, with the
same prompt, scored by the same hidden tests.

**Status:** the harness, the tasks and the reference solutions are done and verified. No model
agent has been run yet, so there are **no results**. The commands to produce them are below.

## Tasks

Ten small command-line programs. Each `tasks/<task>/task.md` is the spec the agent sees, and
`cases.json` holds hidden cases that the agent never sees. A case is one or more steps of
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

The tasks are language-neutral, standard-library-only and need no network. `inventory-edit`
ships a starter program for each language under `tasks/inventory-edit/starter/<lang>/`.

## Reference solutions

`reference/python/<task>/main.py` and `reference/aiol/<task>/` solve every task. The hidden
cases were generated from the Python references with `tools/make_cases.py`. The AIOL references
pass all of them on native code (C) and have unit tests that pass on native and web (JS).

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

1. It creates a fresh workspace: `aiol new` for AIOL, an empty `main.py`/`main.ts` otherwise,
   or the starter for edit tasks.
2. It writes `TASK.md`, `PROMPT.md` (the same instructions for every language) and `AGENTS.md`.
   For AIOL, `AGENTS.md` is the LLM card that `aiol new` writes. For Python and TypeScript it is
   two lines on how the program is run.
3. It puts **shims** first on `PATH` for `aiol`, `python3`/`python` and `node`. Each toolchain
   call is logged, and the workspace sources are snapshotted just before the first call: that
   snapshot is the "first attempt".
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
| first attempt builds / hidden | the sources at the first toolchain call: do they build, and how many cases pass? |
| toolchain calls | logged `aiol`/`python3`/`node` calls (and `aiol mcp` tool calls) per task run |
| failing calls | the calls that exited non-zero. For Python and TS these include the program's own intended error exits, so compare this column within one language over time rather than across languages |
| seconds | wall time of the agent per task run |
| tokens | input (including cache) plus output tokens, when the agent reports them |

To test the harness without a model, use the fake agent. It writes a broken program first and
then copies the reference:

```bash
python3 run.py agent --lang aiol --name oracle --agent "sh $PWD/tools/oracle_agent.sh {lang} {task}"
```

## Fairness notes

- Every language gets the same task text and prompt. The prompt points to `AGENTS.md`, which
  is the only language-specific text. Python and TypeScript need almost none, because the model
  already knows them. AIOL gets its card (about 4K tokens). That is AIOL's real cost of being
  new, and it counts against AIOL in the tokens column.
- Models have seen huge amounts of Python and TypeScript and no AIOL at all. A tie is already
  a result for AIOL. The question v0 can answer is whether diagnostics with fixes, `std search`
  and the card make up for that.
- Python is not type-checked by the harness: "builds" means `py_compile`. TypeScript runs with
  Node's type stripping (Node 22.6+): "builds" means `node --check`, and types are not checked.
  AIOL's "builds" includes full type and effect checking. So AIOL's first-attempt build rate is
  held to a stricter bar.
- Run each configuration several times (`--runs 3` or more). Agent runs are noisy.
- The hidden cases come from the Python reference. Where the spec was ambiguous, the spec was
  fixed rather than the cases, but report any case that looks like it checks Python behavior
  the task does not state.

See [DOGFOOD.md](DOGFOOD.md) for what writing the AIOL references taught the language and tools.
