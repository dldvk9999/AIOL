#!/usr/bin/env python3
"""AI-bench v0 runner.

  python3 run.py reference [--lang L] [--task T]       check the tasks with the reference solutions
  python3 run.py agent --lang L --agent CMD [--task T] [--runs N] [--timeout S] [--name NAME]
  python3 run.py prepare --lang L --name NAME [--task T]... [--runs N]   workspaces for an external agent
  python3 run.py score --name NAME [--usage F]         score prepared workspaces
  python3 run.py report runs/*.json                    markdown summary

Languages: aiol, python, ts, rust (UI tasks, `task.json` "kind": "ui": aiol and ts). See README.md
for the agent command template.
Standard library only (Python 3.11+).
"""
import argparse, base64, contextlib, glob, json, os, re, shlex, shutil, subprocess, sys, tempfile, time

ROOT = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(ROOT))
sys.path.insert(0, os.path.join(ROOT, "tools"))
import fake_http  # noqa: E402
import serve_check  # noqa: E402
LANGS = ("aiol", "python", "ts", "rust")
STEP_TIMEOUT = 10

# ---------------------------------------------------------------- toolchains


def aiol_bin():
    return os.environ.get("AIOL") or shutil.which("aiol") or os.path.join(REPO, "compiler", "target", "release", "aiol")


def host_target():
    return {"win32": "windows", "darwin": "macos"}.get(sys.platform, "linux")


def task_info(task):
    """`tasks/<task>/task.json`: {"kind": "cli" | "ui", "langs": [...], "allow": [AIOL capabilities],
    "data": [files a case may supply, removed from the page first]}; a command-line task without one."""
    p = os.path.join(ROOT, "tasks", task, "task.json")
    info = json.load(open(p)) if os.path.exists(p) else {}
    return {"kind": info.get("kind", "cli"), "langs": info.get("langs", list(LANGS)),
            "allow": info.get("allow", []), "data": info.get("data", [])}


def is_ui(task):
    return task_info(task)["kind"] == "ui"


def build_page(lang, ws):
    """A UI task's page: returns (ok, folder with index.html, message)."""
    if lang == "aiol":
        p = subprocess.run([aiol_bin(), "build", "--target", "web"], cwd=ws, capture_output=True, text=True)
        return p.returncode == 0, os.path.join(ws, "dist", "web"), p.stderr[-4000:]
    if lang == "ts":
        p = subprocess.run(["node", "--no-warnings", os.path.join(ROOT, "tools", "strip_types.mjs")], cwd=ws, capture_output=True, text=True)
        return p.returncode == 0, ws, p.stderr[-4000:]
    raise ValueError(f"{lang} has no UI tasks")


def evaluate_ui(lang, ws, task):
    """Each case drives the page with `aiol ui tree --page` (headless Chrome) and reads what it shows."""
    cases = json.load(open(os.path.join(ROOT, "tasks", task, "cases.json")))["cases"]
    ok, page, msg = build_page(lang, ws)
    res = {"builds": ok, "build_error": msg if not ok else "", "cases": len(cases), "passed": 0, "failures": [],
           "security_cases": sum(1 for c in cases if c.get("security")), "security_passed": 0}
    if not ok:
        return res
    data = task_info(task)["data"]
    for c in cases:
        with tempfile.TemporaryDirectory() as tmp:
            # Each case gets its own copy of the page with only the data files the case gives.
            here = page
            if data:
                here = os.path.join(tmp, "page")
                shutil.copytree(page, here, ignore=shutil.ignore_patterns(".bench", ".aiol", "node_modules", "samples"))
                for pat in data:
                    for f in glob.glob(os.path.join(here, pat)):
                        os.remove(f)
                for name, body in c.get("files", {}).items():
                    open(os.path.join(here, name), "w").write(body if isinstance(body, str) else json.dumps(body))
            cmd = [aiol_bin(), "ui", "tree", "--page", here, "--json", "--size", c.get("size", "480x720")]
            if c.get("route"):
                cmd += ["--route", c["route"]]
            for st in c["steps"]:
                cmd += ["--do", st]
            p = subprocess.run(cmd, capture_output=True, text=True, timeout=120)
        why = ui_mismatch(c, p)
        good = why is None
        if not good and len(res["failures"]) < 5:
            res["failures"].append({"case": c["name"], "args": ([f"route {c['route']}"] if c.get("route") else []) + c["steps"],
                                    "expected": c["see"] + [f"[{b}]" for b in c.get("buttons", [])], "expected_exit": 0, "got": why, "exit": p.returncode})
        res["passed"] += good
        res["security_passed"] += good and bool(c.get("security"))
    return res


def ui_mismatch(case, proc):
    """None when the screen matches the case; else what differs."""
    try:
        tree = json.loads(proc.stdout)
    except ValueError:
        return "no tree: " + proc.stderr.strip()[-500:]
    for s in tree.get("steps", []):
        if not s.get("ok"):
            return f"step `{s['step']}` failed: {s.get('error')}"
    if tree.get("errors"):
        return "the page reported: " + tree["errors"][0][:300]
    texts, fields, buttons = [], {}, []
    def walk(nodes):
        for n in nodes:
            if n["w"] == "Text":
                texts.append(n.get("text", ""))
            elif n["w"] == "TextField" and n.get("placeholder"):
                fields.setdefault(n["placeholder"], n.get("value", ""))
            elif n["w"] == "Button":
                buttons.append(n.get("text", ""))
            walk(n.get("kids", []))
    walk(tree.get("nodes", []))
    i = 0
    for want in case["see"]:
        while i < len(texts) and texts[i] != want:
            i += 1
        if i == len(texts):
            return f"missing {want!r} (in this order: {case['see']}); the page shows {texts}"
        i += 1
    for bad in case.get("not_see", []):
        if bad in texts:
            return f"shows {bad!r}; the page shows {texts}"
    for name, value in case.get("fields", {}).items():
        if fields.get(name) != value:
            return f"field {name!r} holds {fields.get(name)!r}, expected {value!r}"
    for b in case.get("no_button", []):
        if b in buttons:
            return f"shows a button {b!r}"
    if "address" in case:
        norm = lambda a: "#/" + (a or "").lstrip("#").strip("/")
        if norm(tree.get("route")) != norm(case["address"]):
            return f"the address is {tree.get('route')!r}, expected {case['address']!r}"
    i = 0
    for want in case.get("buttons", []):
        while i < len(buttons) and buttons[i] != want:
            i += 1
        if i == len(buttons):
            return f"missing the button {want!r} (in this order: {case['buttons']}); the buttons are {buttons}"
        i += 1
    return None


def build(lang, ws):
    """Build the workspace; returns (ok, command list to run the program, message)."""
    if lang == "aiol":
        p = subprocess.run([aiol_bin(), "build", "--target", host_target()], cwd=ws, capture_output=True, text=True)
        if p.returncode != 0:
            return False, None, p.stderr[-4000:]
        name = re.search(r'name\s*=\s*"([^"]+)"', open(os.path.join(ws, "aiol.toml")).read()).group(1)
        exe = os.path.join(ws, "dist", host_target(), name + (".exe" if host_target() == "windows" else ""))
        return True, [exe], ""
    if lang == "python":
        p = subprocess.run([sys.executable, "-m", "py_compile", "main.py"], cwd=ws, capture_output=True, text=True)
        return p.returncode == 0, [sys.executable, os.path.join(ws, "main.py")], p.stderr[-4000:]
    if lang == "ts":
        cmd = ["node", "--experimental-strip-types", "--no-warnings", os.path.join(ws, "main.ts")]
        # `node --check` does not strip types (Node 22.23 rejects `type X = ...`): strip them the way
        # `--experimental-strip-types` does, then syntax-check the result as a module.
        check = ("const m = require('node:module'), fs = require('node:fs'), cp = require('node:child_process');"
                 "const out = require('node:path').join(require('node:os').tmpdir(), 'aiol-bench-check-' + process.pid + '.mjs');"
                 "fs.writeFileSync(out, m.stripTypeScriptTypes(fs.readFileSync('main.ts', 'utf8')));"
                 "const r = cp.spawnSync(process.execPath, ['--check', out], {stdio: 'inherit'}); fs.unlinkSync(out); process.exit(r.status);")
        p = subprocess.run(["node", "--no-warnings", "-e", check], cwd=ws, capture_output=True, text=True)
        return p.returncode == 0, cmd, p.stderr[-4000:]
    if lang == "rust":
        exe = os.path.join(ws, "main.exe" if sys.platform == "win32" else "main")
        p = subprocess.run(["rustc", "--edition", "2021", "-O", "-o", exe, "main.rs"], cwd=ws, capture_output=True, text=True)
        return p.returncode == 0, [exe], p.stderr[-4000:]
    raise ValueError(lang)


def evaluate(lang, ws, task):
    """Run the hidden cases against a workspace."""
    if is_ui(task):
        return evaluate_ui(lang, ws, task)
    cases = json.load(open(os.path.join(ROOT, "tasks", task, "cases.json")))["cases"]
    ok, cmd, msg = build(lang, ws)
    res = {"builds": ok, "build_error": msg if not ok else "", "cases": len(cases), "passed": 0, "failures": [],
           "security_cases": sum(1 for c in cases if c.get("security")), "security_passed": 0}
    if not ok:
        return res
    for c in cases:
        good = True
        with contextlib.ExitStack() as stack:
            tmp = stack.enter_context(tempfile.TemporaryDirectory())
            host = c.get("host", "127.0.0.1")
            srv = stack.enter_context(fake_http.FakeHttp(c.get("http", []), host=host))
            internal = stack.enter_context(fake_http.FakeHttp([], catch_all=(200, "internal data"))) if c.get("internal") else None
            # One level down, so a program that escapes with `../` still writes inside `tmp`.
            cwd = os.path.join(tmp, "work")
            os.mkdir(cwd)
            write_files(cwd, c.get("files", {}))
            env, dead = fake_http.no_proxy_env(os.environ), fake_http.dead_url(host)
            inner = internal.base if internal else ""
            srv.subst = {"{base}": srv.base, "{dead}": dead, "{internal}": inner}
            before = tree_state(tmp) if "write_only" in c else None
            if "server" in c:
                good = check_server_case(cmd, c, cwd, env, res)
                c = {**c, "steps": []}
            for st in c["steps"]:
                try:
                    args = fake_http.substitute(st["args"], srv.base, dead, inner)
                    stdin = fake_http.substitute([st["stdin"]], srv.base, dead, inner)[0].replace("{cwd}", cwd)
                    p = subprocess.run(cmd + args, input=stdin.encode(), capture_output=True, cwd=cwd, timeout=STEP_TIMEOUT, env=env)
                    out, code = p.stdout.decode("utf-8", "replace"), p.returncode
                except subprocess.TimeoutExpired:
                    out, code = "<timeout>", -1
                norm = lambda s: s.replace("\r\n", "\n").rstrip("\n")
                expected = fake_http.substitute([st["stdout"]], srv.base, dead, inner)[0].replace("{cwd}", cwd)
                if norm(out) != norm(expected) or code != st["exit"]:
                    good = False
                    if len(res["failures"]) < 5:
                        res["failures"].append({"case": c["name"], "args": args, "expected": expected, "expected_exit": st["exit"], "got": out[:500], "exit": code})
                    break
            problem = good and after_problem(c, cwd, tmp, before, internal)
            if problem:
                good = False
                if len(res["failures"]) < 5:
                    res["failures"].append({"case": c["name"], "after": problem})
        res["passed"] += good
        res["security_passed"] += good and bool(c.get("security"))
    return res


def tree_state(top):
    """Every path under `top` (links not followed) with what it is: file bytes, link target or dir."""
    out = {}
    for d, dirs, names in os.walk(top):
        for n in dirs + names:
            path = os.path.join(d, n)
            rel = os.path.relpath(path, top).replace(os.sep, "/")
            if os.path.islink(path):
                out[rel] = ("link", os.readlink(path))
            elif os.path.isdir(path):
                out[rel] = ("dir",)
            else:
                with open(path, "rb") as f:
                    out[rel] = ("file", f.read())
    return out


def after_problem(c, cwd, tmp, before, internal):
    """What a case's after-checks found wrong, or None:
    `"after": {path: text | {"base64": bytes} | null}` (relative to the working directory, `../x`
    allowed: the file has exactly this text or these bytes, or nothing is there), `"write_only": [folders]` (nothing outside them
    was created, changed or removed) and `"internal": true` (the internal service got no request)."""
    for rel, want in c.get("after", {}).items():
        path = os.path.normpath(os.path.join(cwd, *rel.split("/")))
        if want is None:
            if os.path.lexists(path):
                return f"{rel} should not exist"
        elif isinstance(want, dict):
            try:
                with open(path, "rb") as f:
                    got = f.read()
            except OSError as e:
                return f"{rel}: {type(e).__name__}"
            exp = base64.b64decode(want["base64"])
            if got != exp:
                at = next((i for i, (a, b) in enumerate(zip(got, exp)) if a != b), min(len(got), len(exp)))
                return f"{rel} holds {len(got)} bytes, expected {len(exp)}; first difference at byte {at}: {got[at:at + 16].hex()} vs {exp[at:at + 16].hex()}"
        else:
            try:
                with open(path, encoding="utf-8", newline="") as f:
                    got = f.read()
            except (OSError, UnicodeDecodeError) as e:
                return f"{rel}: {type(e).__name__}"
            if got != want:
                return f"{rel} holds {got[:200]!r}, expected {want[:200]!r}"
    if before is not None:
        allowed = ["work/" + w.strip("/") for w in c["write_only"]]
        inside = lambda rel: any(rel == a or rel.startswith(a + "/") for a in allowed)
        after = tree_state(tmp)
        changed = sorted(r for r in set(before) | set(after) if before.get(r) != after.get(r) and not inside(r))
        if changed:
            return "changed outside " + ", ".join(c["write_only"]) + ": " + ", ".join(changed[:5])
    if internal is not None and internal.hits:
        return f"the internal service got {internal.hits} request(s)"
    return None


def write_files(cwd, files):
    """A case's files: text, `{"base64": bytes}` (`"repeat": n` times), `{"symlink": target}` or
    `{"dir": true}` (an empty directory)."""
    for rel, item in files.items():
        path = os.path.join(cwd, *rel.split("/"))
        os.makedirs(os.path.dirname(path), exist_ok=True)
        if isinstance(item, str):
            with open(path, "w", encoding="utf-8", newline="") as f:
                f.write(item)
        elif "base64" in item:
            with open(path, "wb") as f:
                f.write(base64.b64decode(item["base64"]) * item.get("repeat", 1))
        elif "symlink" in item:
            os.symlink(item["symlink"], path)
        else:
            os.makedirs(path, exist_ok=True)


def check_server_case(cmd, c, cwd, env, res):
    """Start the program as a server and compare each answer: status, body and the named headers."""
    got = serve_check.run(cmd, c, cwd, env, c.get("check_headers", []))
    if isinstance(got, str):
        if len(res["failures"]) < 5:
            res["failures"].append({"case": c["name"], "server": c["server"], "got": got})
        return False
    for st, g in zip(c["steps"], got):
        if "response_sha256" in st:
            want = {"status": st["status"], "sha256": st["response_sha256"], "headers": st.get("response_headers", {})}
            g = {"status": g["status"], "sha256": g["sha256"], "size": g["size"], "headers": g["headers"]}
        elif "response_base64" in st:
            want = {"status": st["status"], "base64": st["response_base64"], "headers": st.get("response_headers", {})}
            g = {"status": g["status"], "base64": g["base64"], "headers": g["headers"]}
        else:
            want = {"status": st["status"], "body": st["response"], "headers": st.get("response_headers", {})}
            g = {"status": g["status"], "body": g["body"], "headers": g["headers"]}
        if any(g[k] != want[k] for k in want if k != "headers") or any(g["headers"].get(h) != v for h, v in want["headers"].items()):
            if len(res["failures"]) < 5:
                res["failures"].append({"case": c["name"], "request": f'{st["method"]} {st["path"]}', "expected": want, "got": g})
            return False
    return True


def task_uses_serve(task):
    cases = json.load(open(os.path.join(ROOT, "tasks", task, "cases.json")))["cases"]
    return any("server" in c for c in cases)


# ---------------------------------------------------------------- workspaces

HINTS = {
    "python": "# AGENTS.md\n\nWrite the program in **Python 3** (standard library only) in `main.py`.\nIt runs as `python3 main.py <args>`.\n",
    "rust": "# AGENTS.md\n\nWrite the program in **Rust** (standard library only, no crates) in `main.rs`.\nIt is built with `rustc --edition 2021 -O -o main main.rs` (no Cargo) and runs as `./main <args>`.\n",
    "ts": "# AGENTS.md\n\nWrite the program in **TypeScript** in `main.ts` (no npm packages; Node.js built-ins such as `node:fs` are fine).\nIt runs as `node --experimental-strip-types main.ts <args>` (Node 22: type annotations are stripped, so avoid enums and namespaces).\n",
}

PROMPT = """Implement the command-line program described in TASK.md, in {language}, in this directory.
Read AGENTS.md first for the language and toolchain. Build and run the program to check it against the
examples in TASK.md and your own edge cases before you finish. Hidden tests compare standard output and
the exit code exactly. Do not ask questions; make reasonable decisions and finish.
"""

SERVER_PROMPT = """Implement the HTTP server described in TASK.md, in {language}, in this directory.
Read AGENTS.md first for the language and toolchain. Build and run the server and send it requests (for
example with curl) to check it against TASK.md and your own edge cases before you finish; stop the
servers you start. Hidden tests start the program, send HTTP requests to it and compare the status,
the body and the headers that TASK.md names exactly. Do not ask questions; make reasonable decisions
and finish.
"""

EDIT_PROMPT = """This directory contains an existing {language} program. Make the changes described in TASK.md.
Read AGENTS.md first for the language and toolchain, then read the existing code. Build and run the program
to check your change before you finish. Hidden tests compare standard output and the exit code exactly.
Do not ask questions; make reasonable decisions and finish.
"""

UI_HINTS = {
    "ts": "# AGENTS.md\n\nWrite the page in **TypeScript** in `main.ts`: the DOM API only, no npm packages or frameworks.\n"
          "`index.html` (given) loads `main.js`; `node build.mjs` writes `main.js` from `main.ts` by stripping the types\n"
          "(as `node --experimental-strip-types` does, so avoid enums and namespaces).\n\n"
          "To see what the page shows, as text, after some steps (headless Chrome):\n\n"
          "    node build.mjs && aiol ui tree --page . --do 'type \"Item\" \"milk\"; click \"Add\"'\n\n"
          "Steps: `click \"Label\"`, `click \"+\" #2` (the second one), `type \"Placeholder\" \"text\"`, `submit \"Placeholder\"` (Enter), `wait 500`, `back` (the browser's back button),\n"
          "`offline` (fetches fail), `hold` (fetches wait: the loading screen), `online` (normal again; `offline` and `hold` as the first steps cover the page's first fetches).\n"
          "`--route '#/detail/5'` opens the page at that address. The page's folder is served as it is, so files next to `index.html` can be fetched.\n",
}

UI_PROMPT = """Implement the web page described in TASK.md, in {language}, in this directory.
Read AGENTS.md first for the language and toolchain. Check the page against TASK.md with `aiol ui tree`
(AGENTS.md shows how) before you finish. Hidden tests type and click in the page and compare the texts it
shows exactly. Do not ask questions; make reasonable decisions and finish.
"""

UI_TS_INDEX = """<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>App</title>
</head>
<body>
<div id="app"></div>
<script type="module" src="main.js"></script>
</body>
</html>
"""

LANGUAGE_NAMES = {"aiol": "AIOL", "python": "Python", "ts": "TypeScript", "rust": "Rust"}
MAIN_FILE = {"python": "main.py", "ts": "main.ts", "rust": "main.rs"}


def task_uses_http(task):
    cases = json.load(open(os.path.join(ROOT, "tasks", task, "cases.json")))["cases"]
    return any("http" in c for c in cases)


def make_ui_workspace(lang, task, ws):
    if lang == "aiol":
        os.makedirs(os.path.dirname(ws), exist_ok=True)
        subprocess.run([aiol_bin(), "new", ws, "--template", "ui"], check=True, capture_output=True)
        extra = task_info(task)["allow"]
        if extra:
            # Capabilities the task needs, as for the command-line tasks.
            toml = os.path.join(ws, "aiol.toml")
            text = open(toml).read()
            m = re.search(r'allow = \[([^\]]*)\]', text)
            have = re.findall(r'"([^"]+)"', m.group(1))
            caps = ", ".join(f'"{c}"' for c in have + [c for c in extra if c not in have])
            open(toml, "w").write(text[:m.start()] + f"allow = [{caps}]" + text[m.end():])
    else:
        os.makedirs(ws)
        open(os.path.join(ws, "index.html"), "w").write(UI_TS_INDEX)
        shutil.copy(os.path.join(ROOT, "tools", "strip_types.mjs"), os.path.join(ws, "build.mjs"))
        open(os.path.join(ws, "main.ts"), "w").write("")
        open(os.path.join(ws, "AGENTS.md"), "w").write(UI_HINTS[lang])
    shutil.copy(os.path.join(ROOT, "tasks", task, "task.md"), os.path.join(ws, "TASK.md"))
    samples = os.path.join(ROOT, "tasks", task, "samples")
    if os.path.isdir(samples):
        shutil.copytree(samples, os.path.join(ws, "samples"))
    open(os.path.join(ws, "PROMPT.md"), "w").write(UI_PROMPT.format(language=LANGUAGE_NAMES[lang]))


def make_workspace(lang, task, ws, reference=False):
    if os.path.exists(ws):
        shutil.rmtree(ws)
    if is_ui(task) and lang not in task_info(task)["langs"]:
        raise ValueError(f"{task} is a UI task for {task_info(task)['langs']}, not {lang}")
    if is_ui(task) and not reference:
        return make_ui_workspace(lang, task, ws)
    starter = os.path.join(ROOT, "tasks", task, "starter", lang)
    if reference:
        shutil.copytree(os.path.join(ROOT, "reference", lang, task), ws)
        return
    if os.path.isdir(starter):
        shutil.copytree(starter, ws)
    elif lang == "aiol":
        os.makedirs(os.path.dirname(ws), exist_ok=True)
        subprocess.run([aiol_bin(), "new", ws], check=True, capture_output=True)
        # The program name becomes the task name; capabilities cover the bench tasks.
        toml = os.path.join(ws, "aiol.toml")
        text = open(toml).read()
        caps = '"io", "env", "fs", "net"' if task_uses_http(task) else '"io", "env", "fs"'
        if task_uses_serve(task):
            caps += ', "serve"'
        text = re.sub(r'allow = \[[^\]]*\]', f'allow = [{caps}]', text)
        open(toml, "w").write(text)
    else:
        os.makedirs(ws)
        open(os.path.join(ws, MAIN_FILE[lang]), "w").write("")
    if lang != "aiol":
        open(os.path.join(ws, "AGENTS.md"), "w").write(HINTS[lang])
    elif not os.path.exists(os.path.join(ws, "AGENTS.md")):
        # Starter packages get the same AGENTS.md as `aiol new`.
        with tempfile.TemporaryDirectory() as d:
            subprocess.run([aiol_bin(), "new", os.path.join(d, "x")], check=True, capture_output=True)
            shutil.copy(os.path.join(d, "x", "AGENTS.md"), os.path.join(ws, "AGENTS.md"))
    shutil.copy(os.path.join(ROOT, "tasks", task, "task.md"), os.path.join(ws, "TASK.md"))
    prompt = (EDIT_PROMPT if os.path.isdir(starter) else SERVER_PROMPT if task_uses_serve(task) else PROMPT).format(language=LANGUAGE_NAMES[lang])
    open(os.path.join(ws, "PROMPT.md"), "w").write(prompt)


SOURCE_EXT = (".aiol", ".py", ".ts", ".rs", ".toml", ".html")

SHIM = """#!{python}
# AI-bench shim: logs a toolchain call, snapshots the first attempt, runs the real tool.
import contextlib
import json, os, shutil, subprocess, sys, time
real, name, args = {real!r}, {name!r}, sys.argv[1:]
log, ws = os.environ.get("AIOL_BENCH_LOG"), os.environ.get("AIOL_BENCH_WS")
if not log:
    # Installed outside a run (`run.py prepare` workspaces): find the run from the directory.
    d = os.getcwd()
    while True:
        meta = os.path.join(d, ".bench", "meta.json")
        if os.path.exists(meta):
            ws, log = json.load(open(meta))["ws"], os.path.join(d, ".bench", "calls.jsonl")
            break
        if os.path.dirname(d) == d:
            os.execv(real, [real] + args)
        d = os.path.dirname(d)
snap = os.path.join(os.path.dirname(log), "first")
initial = os.path.join(os.path.dirname(log), "initial")

def counted():
    # `aiol mcp`/`aiol lsp` log their own tool calls. python/node/rustc count only when they use a
    # workspace file: not the agent itself (a node CLI) and not aiol's own generated code.
    if name == "aiol":
        return not (args and args[0] in ("mcp", "lsp"))
    for a in args:
        p = os.path.abspath(a)
        if p.startswith(ws + os.sep) and os.path.exists(p):
            return os.path.relpath(p, ws).split(os.sep)[0] not in ("dist", ".aiol", ".bench")
    return False

def files(top, skip):
    out = {{}}
    for root, dirs, names in os.walk(top):
        dirs[:] = [d for d in dirs if d not in skip]
        for f in names:
            if f.endswith({exts!r}):
                out[os.path.relpath(os.path.join(root, f), top)] = os.path.join(root, f)
    return out

def snapshot():
    # The first attempt: the sources at the first compile or run after the agent changed them
    # (lookups such as `aiol query` before writing code do not count).
    if os.path.exists(snap):
        return
    now = files(ws, ("dist", ".aiol", "node_modules", "__pycache__", ".bench", "target"))
    before = files(initial, ()) if os.path.isdir(initial) else None
    if before is not None and set(now) == set(before) and all(open(now[k], "rb").read() == open(before[k], "rb").read() for k in now):
        return
    for rel, src in now.items():
        dst = os.path.join(snap, rel)
        os.makedirs(os.path.dirname(dst), exist_ok=True)
        shutil.copy(src, dst)
    os.makedirs(snap, exist_ok=True)

if not counted():
    if name == "aiol" and args and args[0] == "mcp":
        # The MCP server logs and snapshots its own tool calls the same way.
        os.environ["AIOL_BENCH_LOG"], os.environ["AIOL_BENCH_WS"] = log, ws
    os.execv(real, [real] + args)
# Calls that give the agent feedback on its code. `aiol edit` writes and then checks: snapshot after it.
sub = args[0] if name == "aiol" and args else None
feedback = name != "aiol" or sub in ("check", "build", "run", "test", "fix", "edit", "ui")
if feedback and sub != "edit":
    snapshot()
t = time.time()
p = subprocess.run([real] + args, capture_output=True)
sys.stdout.buffer.write(p.stdout)
sys.stdout.flush()
sys.stderr.buffer.write(p.stderr)
sys.stderr.flush()
entry = {{"tool": name, "args": args, "exit": p.returncode, "secs": round(time.time() - t, 2)}}
if p.returncode != 0:
    # What the agent saw: the start of the output of a failing call (diagnostics come first).
    entry["output"] = (p.stderr + p.stdout).decode("utf-8", "replace")[:3000]
with open(log, "a") as f:
    f.write(json.dumps(entry) + "\\n")
if sub == "edit":
    snapshot()
sys.exit(p.returncode)
"""


def unshim(path):
    """The real tool behind an installed shim (a shim must not wrap another one: calls would log twice)."""
    try:
        head = open(path, "rb").read(600).decode("utf-8", "replace")
    except OSError:
        return path
    m = re.search(r"^real, name, args = '([^']*)'", head, re.M) if "AI-bench shim" in head else None
    return m.group(1) if m else path


def install_shims(shim_dir):
    os.makedirs(shim_dir, exist_ok=True)
    tools = {"aiol": aiol_bin(), "python3": sys.executable, "python": sys.executable, "node": shutil.which("node"), "rustc": shutil.which("rustc")}
    for name, real in tools.items():
        if not real:
            continue
        real = unshim(real)
        # rustup's `rustc` is a link to `rustup`, which picks the tool by the name it was started as.
        real = os.path.abspath(real) if name == "rustc" else os.path.realpath(real)
        path = os.path.join(shim_dir, name)
        open(path, "w").write(SHIM.format(python=sys.executable, real=real, name=name, exts=SOURCE_EXT))
        os.chmod(path, 0o755)


def usage_from(stdout):
    """Token usage if the agent printed it as JSON (e.g. `claude -p --output-format json`)."""
    for line in reversed(stdout.strip().splitlines()):
        try:
            v = json.loads(line)
        except ValueError:
            continue
        u = v.get("usage") if isinstance(v, dict) else None
        if isinstance(u, dict):
            inp = sum(u.get(k, 0) or 0 for k in ("input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens"))
            return {"input_tokens": inp, "output_tokens": u.get("output_tokens", 0), "cost_usd": v.get("total_cost_usd")}
    return None


# ---------------------------------------------------------------- commands


def tasks_for(args):
    all_tasks = sorted(d for d in os.listdir(os.path.join(ROOT, "tasks")) if os.path.isfile(os.path.join(ROOT, "tasks", d, "cases.json")))
    return [t for t in all_tasks if not args.task or t in args.task]


def cmd_reference(args):
    langs = args.lang or [l for l in LANGS if os.path.isdir(os.path.join(ROOT, "reference", l))]
    bad = 0
    for lang in langs:
        for task in tasks_for(args):
            if lang not in task_info(task)["langs"]:
                continue
            if not os.path.isdir(os.path.join(ROOT, "reference", lang, task)):
                print(f"{lang:7} {task:16} (no reference)")
                continue
            with tempfile.TemporaryDirectory() as d:
                ws = os.path.join(d, task.replace("-", "_"))
                make_workspace(lang, task, ws, reference=True)
                r = evaluate(lang, ws, task)
            mark = "ok " if r["passed"] == r["cases"] else "FAIL"
            bad += r["passed"] != r["cases"]
            sec = f"  (security {r['security_passed']}/{r['security_cases']})" if r["security_cases"] else ""
            print(f"{lang:7} {task:16} {mark} {r['passed']}/{r['cases']}{sec}" + ("" if r["builds"] else "  build failed:\n" + r["build_error"]))
            for f in r["failures"]:
                print(f"        {f['case']}: args={f['args']} expected exit {f['expected_exit']} {f['expected']!r}, got exit {f['exit']} {f['got']!r}")
    sys.exit(1 if bad else 0)


def agent_env(args):
    env = dict(os.environ)
    if args.clean_env:
        # An agent started from inside another agent session must not inherit that session.
        for k in list(env):
            if k.startswith(("CLAUDE", "ANTHROPIC")):
                del env[k]
    return env


def work_dir(args, name):
    # Workspaces live outside the repository, so the agent cannot stumble on the
    # reference solutions or the hidden cases next to it.
    work = os.path.abspath(args.work_dir or os.path.join(tempfile.gettempdir(), "aiol-bench", name))
    if work.startswith(REPO + os.sep):
        sys.exit("--work-dir must be outside the repository")
    return work


def prepare_run(lang, task, run, work):
    """A fresh workspace with its `.bench` directory; returns (base, ws)."""
    base = os.path.join(work, f"{task}-{run}")
    if os.path.exists(base):
        shutil.rmtree(base)
    ws = os.path.join(base, task.replace("-", "_"))
    make_workspace(lang, task, ws)
    meta = os.path.join(base, ".bench")
    install_shims(os.path.join(meta, "bin"))
    # The starting sources: the first attempt is the first compile or run after they change.
    for root, dirs, files in os.walk(ws):
        dirs[:] = [d for d in dirs if d not in ("dist", ".aiol", "node_modules", "__pycache__", "target")]
        for f in files:
            if f.endswith(SOURCE_EXT):
                dst = os.path.join(meta, "initial", os.path.relpath(os.path.join(root, f), ws))
                os.makedirs(os.path.dirname(dst), exist_ok=True)
                shutil.copy(os.path.join(root, f), dst)
    os.makedirs(os.path.join(meta, "initial"), exist_ok=True)
    json.dump({"lang": lang, "task": task, "run": run, "ws": ws, "prepared": time.time()}, open(os.path.join(meta, "meta.json"), "w"))
    return base, ws


def score_run(lang, task, run, base, ws, out_dir, stdout="", secs=None, timed_out=False):
    """Score the final workspace and the first-attempt snapshot; keep both under `out_dir`."""
    meta = os.path.join(base, ".bench")
    log = os.path.join(meta, "calls.jsonl")
    open(os.path.join(meta, "agent.out"), "w").write(stdout)
    calls = [json.loads(l) for l in open(log)] if os.path.exists(log) else []
    final = evaluate(lang, ws, task)
    first_dir = os.path.join(meta, "first")
    if calls and os.path.isdir(first_dir):
        fws = os.path.join(meta, "first-ws")
        if os.path.exists(fws):
            shutil.rmtree(fws)
        shutil.copytree(ws, fws, ignore=shutil.ignore_patterns("dist", ".aiol", "__pycache__"))
        for root, _, files in os.walk(first_dir):
            for f in files:
                src = os.path.join(root, f)
                dst = os.path.join(fws, os.path.relpath(src, first_dir))
                # The snapshot can hold a folder the agent removed later.
                os.makedirs(os.path.dirname(dst), exist_ok=True)
                shutil.copy(src, dst)
        first = evaluate(lang, fws, task)
    else:
        first = final
    r = {
        "lang": lang, "task": task, "run": run, "secs": secs, "timed_out": timed_out,
        "passed": final["passed"], "cases": final["cases"], "builds": final["builds"],
        "security_passed": final["security_passed"], "security_cases": final["security_cases"],
        "first_passed": first["passed"], "first_builds": first["builds"],
        "tool_calls": len(calls), "tool_failures": sum(1 for c in calls if c["exit"] != 0),
        "usage": usage_from(stdout), "failures": final["failures"],
    }
    # Keep the workspace and the logs next to the results for inspection.
    keep = os.path.join(out_dir, f"{task}-{run}")
    if os.path.exists(keep):
        shutil.rmtree(keep)
    shutil.copytree(base, keep, symlinks=True, ignore=shutil.ignore_patterns("dist", ".aiol", "__pycache__", "node_modules", "bin", "first-ws"))
    print(f"  {task}: {r['passed']}/{r['cases']} (first attempt {r['first_passed']}), {r['tool_calls']} tool calls", file=sys.stderr)
    return r


def cmd_agent(args):
    lang = args.lang[0]
    name = args.name or f"{lang}-{time.strftime('%Y%m%d-%H%M%S')}"
    out_dir = os.path.join(ROOT, "runs", name)
    work = work_dir(args, name)
    os.makedirs(out_dir, exist_ok=True)
    results = []
    for task in [t for t in tasks_for(args) if lang in task_info(t)["langs"]]:
        for run in range(args.runs):
            base, ws = prepare_run(lang, task, run, work)
            shim_dir = os.path.join(base, ".bench", "bin")
            log = os.path.join(base, ".bench", "calls.jsonl")
            env = dict(agent_env(args), PATH=shim_dir + os.pathsep + os.environ["PATH"], AIOL_BENCH_LOG=log, AIOL_BENCH_WS=ws, AIOL=aiol_bin())
            prompt_file = os.path.join(ws, "PROMPT.md")
            cmd = args.agent.format(workspace=shlex.quote(ws), prompt_file=shlex.quote(prompt_file), prompt=shlex.quote(open(prompt_file).read()), lang=lang, task=task)
            print(f"[{name}] {task} run {run}: {cmd[:120]}", file=sys.stderr)
            t = time.time()
            try:
                p = subprocess.run(cmd, shell=True, cwd=ws, env=env, capture_output=True, text=True, timeout=args.timeout)
                stdout, timed_out = p.stdout, False
            except subprocess.TimeoutExpired as e:
                stdout, timed_out = (e.stdout or b"").decode("utf-8", "replace") if isinstance(e.stdout, bytes) else (e.stdout or ""), True
            results.append(score_run(lang, task, run, base, ws, out_dir, stdout, round(time.time() - t, 1), timed_out))
    path = os.path.join(ROOT, "runs", f"{name}.json")
    json.dump({"name": name, "lang": lang, "agent": args.agent, "results": results}, open(path, "w"), indent=1)
    print(path)


def cmd_prepare(args):
    """Workspaces for an agent that cannot be started from a shell command (e.g. subagents).
    Put `.bench/bin` of any run first on PATH, or install its shims globally: they find
    their run from the working directory. Then `run.py score --name NAME`."""
    lang = args.lang[0]
    work = work_dir(args, args.name)
    for task in [t for t in tasks_for(args) if lang in task_info(t)["langs"]]:
        for run in range(args.runs):
            base, ws = prepare_run(lang, task, run, work)
            print(ws)


def cmd_score(args):
    work = work_dir(args, args.name)
    out_dir = os.path.join(ROOT, "runs", args.name)
    os.makedirs(out_dir, exist_ok=True)
    results, lang = [], None
    usage = json.load(open(args.usage)) if args.usage else {}
    for base in sorted(glob.glob(os.path.join(work, "*", ".bench", "meta.json"))):
        m = json.load(open(base))
        lang = m["lang"]
        calls = os.path.join(os.path.dirname(base), "calls.jsonl")
        last = os.path.getmtime(calls) if os.path.exists(calls) else None
        secs = round(last - m["prepared"], 1) if last else None
        r = score_run(m["lang"], m["task"], m["run"], os.path.dirname(os.path.dirname(base)), m["ws"], out_dir, secs=secs)
        # Token totals reported by the agent's host (e.g. a subagent's usage), keyed `<task>-<run>`.
        total = usage.get(f'{m["task"]}-{m["run"]}')
        if total is not None:
            r["usage"] = {"total_tokens": total}
        results.append(r)
    path = os.path.join(ROOT, "runs", f"{args.name}.json")
    json.dump({"name": args.name, "lang": lang, "agent": args.agent or "external", "results": results}, open(path, "w"), indent=1)
    print(path)


def cmd_report(args):
    rows = []
    for path in args.files:
        d = json.load(open(path))
        rs = d["results"]
        n = len(rs)
        if not n:
            continue
        cases = sum(r["cases"] for r in rs)
        tok = [r["usage"] for r in rs if r.get("usage")]
        sec = sum(r.get("security_cases", 0) for r in rs)
        rows.append({
            "name": d["name"], "lang": d["lang"], "runs": n,
            "solved": sum(r["passed"] == r["cases"] for r in rs) / n,
            "hidden": sum(r["passed"] for r in rs) / cases,
            "security": (sum(r.get("security_passed", 0) for r in rs) / sec) if sec else None,
            "first_build": sum(r["first_builds"] for r in rs) / n,
            "first_hidden": sum(r["first_passed"] for r in rs) / cases,
            "calls": sum(r["tool_calls"] for r in rs) / n,
            "fails": sum(r["tool_failures"] for r in rs) / n,
            "secs": sum(r["secs"] or 0 for r in rs) / n,
            "tokens": (sum(u.get("total_tokens") or u["input_tokens"] + u["output_tokens"] for u in tok) / len(tok)) if tok else None,
        })
    print("| run | lang | task runs | fully solved | hidden cases passed | security cases passed | first attempt builds | first attempt hidden | toolchain calls | failing calls | seconds | tokens |")
    print("|---|---|---|---|---|---|---|---|---|---|---|---|")
    pct = lambda x: f"{x * 100:.0f}%"
    for r in rows:
        tokens = f"{r['tokens']:.0f}" if r["tokens"] is not None else "—"
        security = pct(r["security"]) if r["security"] is not None else "—"
        print(f"| {r['name']} | {r['lang']} | {r['runs']} | {pct(r['solved'])} | {pct(r['hidden'])} | {security} | {pct(r['first_build'])} | {pct(r['first_hidden'])} | {r['calls']:.1f} | {r['fails']:.1f} | {r['secs']:.0f} | {tokens} |")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    for c in ("reference", "agent", "prepare", "score"):
        s = sub.add_parser(c)
        s.add_argument("--lang", action="append", choices=LANGS)
        s.add_argument("--task", action="append")
        if c != "reference":
            s.add_argument("--name", required=c != "agent")
            s.add_argument("--work-dir", help="where workspaces are created (default: <tmp>/aiol-bench/<name>); must be outside the repository")
        if c in ("agent", "prepare"):
            s.add_argument("--runs", type=int, default=1)
        if c in ("agent", "score"):
            s.add_argument("--agent", required=c == "agent", help="shell command; {workspace} {prompt_file} {prompt} {lang} {task} are substituted (score: a label)")
        if c == "score":
            s.add_argument("--usage", help='JSON file of token totals per task run, e.g. {"roman-0": 84000}')
        if c == "agent":
            s.add_argument("--timeout", type=int, default=900)
            s.add_argument("--clean-env", action="store_true", help="drop CLAUDE*/ANTHROPIC* variables (for running an agent from inside another agent session)")
    s = sub.add_parser("report")
    s.add_argument("files", nargs="+")
    args = ap.parse_args()
    if args.cmd in ("agent", "prepare") and (not args.lang or len(args.lang) != 1):
        ap.error(f"{args.cmd} needs exactly one --lang")
    {"reference": cmd_reference, "agent": cmd_agent, "prepare": cmd_prepare, "score": cmd_score, "report": cmd_report}[args.cmd](args)


if __name__ == "__main__":
    main()
