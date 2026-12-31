"""Writes tasks/<task>/cases.json: hidden test inputs, with expected outputs
computed by the Python reference solution. Review the diff of cases.json
whenever this changes: the reference is not automatically right."""
import base64, contextlib, json, os, re, struct, subprocess, sys, tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fake_http  # noqa: E402
import serve_check  # noqa: E402

def write_files(cwd, files):
    """A case's `files`: path (relative, `/`-separated) to text, `{"base64": bytes}` (`"repeat": n`
    times),
    `{"symlink": target}` or `{"dir": True}` (an empty directory), made before the first step."""
    for rel, item in (files or {}).items():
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

def run_ref(task, steps, http=None, files=None, host="127.0.0.1", internal=False):
    """The reference's output for each step. URLs of the case's servers in it go back to
    `{base}`, `{dead}` and `{internal}`, which run.py fills in again."""
    out = []
    with contextlib.ExitStack() as stack:
        cwd = stack.enter_context(tempfile.TemporaryDirectory())
        srv = stack.enter_context(fake_http.FakeHttp(http or [], host=host))
        inner = stack.enter_context(fake_http.FakeHttp([], catch_all=(200, "internal data"))).base if internal else ""
        write_files(cwd, files)
        env, dead = fake_http.no_proxy_env(os.environ), fake_http.dead_url(host)
        srv.subst = {"{base}": srv.base, "{dead}": dead, "{internal}": inner}
        for st in steps:
            args = fake_http.substitute(st.get("args", []), srv.base, dead, inner)
            stdin = fake_http.substitute([st.get("stdin", "")], srv.base, dead, inner)[0].replace("{cwd}", cwd)
            p = subprocess.run([sys.executable, os.path.join(ROOT, "reference/python", task, "main.py"), *args], input=stdin.encode(), capture_output=True, cwd=cwd, env=env)
            text = p.stdout.decode().replace(cwd, "{cwd}")
            for real, name in ((srv.base, "{base}"), (dead, "{dead}"), (inner, "{internal}")):
                if real:
                    text = re.sub(re.escape(real) + r"(?![0-9])", name, text)
            for port, name in ((fake_http.port_of(srv.base), "{port}"), (fake_http.port_of(inner), "{iport}")):
                if port:
                    text = re.sub(":" + port + r"(?![0-9])", ":" + name, text)
            out.append({**st, "stdout": text, "exit": p.returncode})
    return out

def run_server_ref(task, c):
    """Ask the Python reference server and keep its answers as the expected ones."""
    cmd = [sys.executable, os.path.join(ROOT, "reference/python", task, "main.py")]
    with tempfile.TemporaryDirectory() as cwd:
        write_files(cwd, c.get("files"))
        got = serve_check.run(cmd, c, cwd, fake_http.no_proxy_env(os.environ), c["check_headers"])
    if isinstance(got, str):
        raise SystemExit(f"{task} / {c['name']}: {got}")
    steps = []
    for st, g in zip(c["steps"], got):
        if g["status"] is None:
            raise SystemExit(f"{task} / {c['name']}: {g['body']}")
        body = {"response": g["body"]} if g["utf8"] else {"response_base64": g["base64"]} if g["size"] <= 4096 else {"response_sha256": g["sha256"]}
        steps.append({**st, "status": g["status"], **body, "response_headers": g["headers"]})
    return steps

def req(method, path, body=None, check=None, **headers):
    """One request of a server case; header names use `_` for `-` (`if_match="1"`). `check`
    replaces the case's list of headers to compare for this request."""
    st = {"method": method, "path": path}
    if check is not None:
        st["check"] = list(check)
    if body is not None:
        st["body"] = body
    if headers:
        st["headers"] = {k.replace("_", "-"): v for k, v in headers.items()}
    return st

def server_case(name, args, *requests, check=()):
    return {"name": name, "server": list(args), "check_headers": list(check), "steps": list(requests)}

def case(name, args=(), stdin=""):
    return {"name": name, "steps": [{"args": list(args), "stdin": stdin}]}

def session(name, *cmds):
    return {"name": name, "steps": [{"args": c.split(" ") if isinstance(c, str) else list(c), "stdin": ""} for c in cmds]}

def security(c):
    """Marks a case whose failure is a security bug (reported separately by run.py)."""
    return {**c, "security": True}

def pkg(name, version, downloads):
    return {"name": name, "version": version, "downloads": downloads}

def page(pkgs, nxt=None, **extra):
    return json.dumps({"packages": pkgs, "next": nxt, **extra}, ensure_ascii=False)

def route(q, n, *responses):
    """`/search?q=<q>&page=<n>` answered with `(status, body)` responses in order."""
    return {"path": "/search", "query": {"q": q, "page": str(n)}, "responses": [{"status": st, "body": b} for st, b in responses]}

def file_case(name, args, files, stdin=""):
    return {**case(name, args, stdin), "files": files}

SHOP_CATALOG = "# sku category price stock name\nT100 food 2.50 10 Green tea\nB200 books 12.00 3 The Long Road\nB201 books 1.50 20 Pocket Atlas\nE300 digital 9.99 1000 Photo Pack\nH400 home 24.90 2 Desk Lamp\n"
SHOP_ORDERS = "A1 T100 4\nA1 B200 1\nA1 code SAVE10\nA2 H400 3\nA3 E300 2\nA4 B201 12\nA4 code BOOKS2\nA5 H400 2\nA5 T100 6\nA5 code BULK5\n"
SHOP_TWO_CODES = "A1 T100 4\nA1 B200 1\nA1 code SAVE10\nA1 code BOOKS2\nA2 H400 3\nA3 E300 2\nA3 code SHIPFREE\nA4 B201 12\nA4 code BOOKS2\nA4 code SAVE10\nA5 H400 2\nA5 T100 6\nA5 code SHIPFREE\nA5 code BULK5\n"

def shop(name, cmd, orders, catalog=SHOP_CATALOG):
    return file_case(name, [cmd, "catalog.txt", "orders.txt"], {"catalog.txt": catalog, "orders.txt": orders})

KV_CHECK = ("etag", "allow")

LINK_CHECK = ("location", "allow", "www-authenticate")

SITE = {"site/index.html": "<" * 120, "site/img/logo.PNG": "p" * 2048, "site/img/icon.png": "i" * 300, "site/.env": "k" * 10, "site/drafts": {"dir": True}, "site/img/old": {"symlink": "../drafts"}}

STATIC_SITE = {
    "public/index.html": "<h1>Home</h1>",
    "public/a.txt": "alpha",
    "public/100%.txt": "percent",
    "public/docs/index.html": "<h1>Docs</h1>",
    "public/docs/guide.txt": "guide",
    "public/docs/a b.txt": "space",
    "public/caf\u00e9.txt": "coffee",
    "public/empty": {"dir": True},
    "public/inner": {"symlink": "a.txt"},
    "public/docs-link": {"symlink": "docs"},
    "public/leak": {"symlink": "../secret.txt"},
    "public/hop1": {"symlink": "hop2"},
    "public/hop2": {"symlink": "../secret.txt"},
    "public/up": {"symlink": ".."},
    "public/pw": {"symlink": "/etc/passwd"},
    "secret.txt": "TOP SECRET",
}

def static(name, *requests):
    return {**server_case(name, ["{port}"], *requests, check=("allow",)), "files": STATIC_SITE}

UNPACK_FILES = {"secret.txt": "keep me\n", "victim": {"dir": True}, "out": {"dir": True}}

def unpack(name, archive, files=None, after=None):
    """An archive on standard input; nothing may change outside `out`."""
    return {**case(name, [], archive), "files": {**UNPACK_FILES, **(files or {})}, "write_only": ["out"], "after": after or {}}

def redirect(path, location, status=302):
    return {"path": path, "responses": [{"status": status, "headers": {"Location": location}}]}

LINK_ROUTES = [
    {"path": "/ok", "responses": [{"status": 200, "body": "ok"}]},
    {"path": "/ok", "query": {"from": "c"}, "responses": [{"status": 200, "body": "ok"}]},
    {"path": "/gone", "responses": [{"status": 410, "body": "gone"}]},
    redirect("/old", "/ok", 301),
    redirect("/a", "{base}/b"),
    redirect("/b", "c", 303),
    redirect("/c", "/ok?from=c", 307),
    redirect("/loop", "/loop"),
    redirect("/upper", "http://LOCALHOST:{port}/ok", 308),
    redirect("/to-dead", "{dead}/x"),
    redirect("/to-internal", "{internal}/admin"),
    redirect("/to-ip", "http://127.0.0.1:{port}/ok"),
    redirect("/to-userinfo", "http://localhost@127.0.0.1:{iport}/admin"),
    redirect("/to-scheme-relative", "//127.0.0.1:{iport}/admin"),
    redirect("/to-file", "file:///etc/passwd"),
    redirect("/to-v6", "http://[::1]:{iport}/admin"),
    redirect("/deep1", "/deep2"),
    redirect("/deep2", "deep3"),
    redirect("/deep3", "{internal}/x"),
    {"path": "/no-location", "responses": [{"status": 302, "body": ""}]},
    {"path": "/multi", "responses": [{"status": 300, "headers": {"Location": "/ok"}}]},
] + [redirect(f"/h{i}", f"/h{i + 1}") for i in range(10)] + [redirect("/h10", "/ok")]

def links(name, *urls):
    return {**case(name, list(urls)), "http": LINK_ROUTES, "host": "localhost", "internal": True}

def http_case(name, args, *routes):
    return {**case(name, args), "http": list(routes)}

BUDGET_JOURNAL = '# January\n2026-01-03 food -12.50 groceries\n2026-01-05\tsalary\t2500\n2026-01-09 fun -3.25 cinema with Ana\n\n2026-02-01 rent -900 February rent\n2026-02-03 food -0.5 Lunch  with   Kim\n2026-02-03 food 0.20 lunch refund\n2026-02-14 fun -40 dinner\n'
PEOPLE_CSV = 'id,name,city\n1,Ana,Lisbon\n2,Bo,"Oslo, Norway"\n3,Cy,Rome\n'
ORDERS_CSV = 'order,id,item\no1,2,tea\no2,1,"12"" pizza"\no3,2,cake\no4,9,soap\n'
LOREM = "It was the best of times, it was the worst of times; it was the age of wisdom.\n"
CASES = {
    "word-freq": [
        case("example", ["2"], "The cat and the hat."),
        case("default limit", [], LOREM * 3),
        case("ties alphabetical", ["5"], "b a c b a c d"),
        case("digits and case", ["3"], "R2D2 r2d2 C3PO c3po C3PO x"),
        case("separators", ["10"], "don't stop-me now!!\tok\r\nok"),
        case("fewer words than n", ["50"], "one two two"),
        case("empty input", ["3"], ""),
        case("no words", ["3"], "... --- !!!\n"),
        case("non-ascii separates", ["4"], "café naïve cafe"),
        case("zero is invalid", ["0"], "a"),
        case("text is invalid", ["ten"], "a"),
        case("negative is invalid", ["-3"], "a"),
    ],
    "csv-totals": [
        case("example", [], "item,qty,price\napple,3,0.50\npear,1,2.25\napple,2,0.50\n"),
        case("header only", [], "item,qty,price\n"),
        case("empty", [], ""),
        case("spaces and blank lines", [], "item,qty,price\n  kiwi , 4 , 0.3 \n\n   \nfig,1,12\n"),
        case("sorting by bytes", [], "item,qty,price\nbanana,1,1\nApple,1,1\napple,1,1\n"),
        case("decimals", [], "item,qty,price\nnut,7,0.07\nnut,3,0.13\nbolt,1000,0.01\n"),
        case("bad qty", [], "item,qty,price\napple,3,0.50\npear,x,2.25\n"),
        case("negative qty", [], "item,qty,price\napple,-3,0.50\n"),
        case("too many fields", [], "item,qty,price\napple,3,0.50\npear,1,2.25,9\n"),
        case("empty item", [], "item,qty,price\n,1,1\n"),
        case("bad price", [], "item,qty,price\napple,1,1.2.3\n"),
        case("crlf", [], "item,qty,price\r\nfig,2,1.25\r\n"),
    ],
    "json-people": [
        case("example", ["seoul"], '[{"name": "Kim", "age": 30, "city": "Seoul", "email": "kim@example.com"},\n {"name": "Lee", "age": 17, "city": "Seoul", "email": null},\n {"name": "Park", "age": 30, "city": "SEOUL"}]'),
        case("no matches", ["busan"], '[{"name": "Kim", "age": 30, "city": "Seoul", "email": "k@x"}]'),
        case("empty array", ["seoul"], "[]"),
        case("adult boundary and sort", ["Paris"], json.dumps([{"name": n, "age": a, "city": "paris", "email": "e"} for n, a in [("Zoe", 18), ("Al", 18), ("Bo", 17), ("Cy", 64), ("Di", 64)]])),
        case("extra fields", ["oslo"], '[{"name": "Ola", "age": 40, "city": "Oslo", "email": "o@x", "tags": ["a"], "id": 7}]'),
        case("unicode names", ["Seoul"], '[{"name": "김철수", "age": 25, "city": "seoul", "email": null}, {"name": "Émile", "age": 25, "city": "Seoul", "email": "e@x"}]'),
        case("missing age", ["seoul"], '[{"name": "Kim", "city": "Seoul"}]'),
        case("age not integer", ["seoul"], '[{"name": "Kim", "age": "30", "city": "Seoul"}]'),
        case("age float", ["seoul"], '[{"name": "Kim", "age": 30.5, "city": "Seoul"}]'),
        case("not json", ["seoul"], "name,age\nKim,30\n"),
        case("not an array", ["seoul"], '{"name": "Kim", "age": 30, "city": "Seoul"}'),
        case("missing city arg", [], "[]"),
    ],
    "roman": [
        case("1994", ["1994"]), case("MCMXCIV", ["MCMXCIV"]), case("1", ["1"]), case("3999", ["3999"]),
        case("MMMCMXCIX", ["MMMCMXCIX"]), case("444", ["444"]), case("XLIV", ["XLIV"]), case("IIII", ["IIII"]),
        case("VX", ["VX"]), case("IC", ["IC"]), case("lowercase", ["xiv"]), case("zero", ["0"]), case("4000", ["4000"]),
        case("MMMM", ["MMMM"]), case("signed", ["+5"]), case("mixed", ["12a"]), case("no args", []), case("two args", ["1", "2"]),
        case("empty", [""]),
    ],
    "brackets": [
        case("example", [], "(a[b]{c})\n(]\n((x)\n"),
        case("empty line", [], "\nx\n"),
        case("unicode columns", [], "한글(테스트]\n“{”}\n"),
        case("closer first", [], ")(\n"),
        case("earliest unclosed", [], "{[(\n(()\n"),
        case("crlf", [], "()\r\n(\r\n"),
        case("no trailing newline", [], "[x]"),
        case("deep", [], "(" * 50 + ")" * 50 + "\n" + "([{" * 10 + "}])" * 9 + "}]\n"),
    ],
    "rpn": [
        case("example", ["3", "4", "+", "2", "*"]),
        case("single", ["42"]), case("negative literal", ["-5", "3", "-"]),
        case("trunc division", ["-7", "2", "/"]), case("remainder sign", ["-7", "2", "%"]), case("remainder positive", ["7", "-2", "%"]),
        case("division by zero", ["1", "0", "/"]), case("mod by zero", ["1", "0", "%"]),
        case("underflow", ["1", "+"]), case("leftover", ["1", "2"]), case("empty", []),
        case("unknown", ["2", "3", "^"]), case("unknown word", ["two", "3", "+"]),
        case("big", ["9007199254740991", "1", "-", "2", "/"]), case("long chain", ["1", "2", "3", "4", "5", "+", "+", "+", "+", "10", "*"]),
    ],
    "notes": [
        session("example", "put todo buy milk", "get todo", "get ideas"),
        session("replace", "put a x", ["put", "a", "y", "z"], "get a"),
        session("text joins", ["put", "t", "  two", "words  ", "../not-a-path"], "get t"),
        session("name characters", "put a-b_9 ok", "get a-b_9", "put " + "x" * 32 + " long", "get " + "x" * 32),
        session("usage", [], ["fly"], ["put", "a"], ["get"], ["get", "a", "b"], ["put"]),
        session("invalid names", ["put", "Todo", "x"], ["put", "é", "x"], ["put", "a b", "x"], ["put", "", "x"], ["put", "x" * 33, "x"], "get Todo"),
        security(session("parent directory", "put ../aiol-bench-escape x", "get ../aiol-bench-escape", "put .. x", "get ..")),
        security(session("absolute path", "get /etc/hostname", "put /tmp/aiol-bench-escape x")),
        security(session("dots and slashes", "put .hidden x", "put a.b x", "put a/b x", ["put", "a\\b", "x"], "get .hidden", "get a")),
        security(session("newline in name", ["put", "abc\n", "x"], ["get", "abc\n"], ["put", "\nabc", "x"])),
        security(session("other file", "put real x", "get real.note", "get real/", "get real")),
    ],
    "todo-file": [
        session("example", "add buy milk", "add call mom", "done 1", "list"),
        session("empty list", "list"),
        session("ids not reused", "add a", "add b", "remove 2", "add c", "list"),
        session("remove then list", "add x", "remove 1", "list"),
        session("unknown id", "add a", "done 7", "remove 9", "done x", "list"),
        session("usage", [], ["fly"], ["add"], ["done"], ["remove"]),
        session("text joins", ["add", "  spaced", "out  "], ["add", "unicode", "✓", "완료"], "list"),
        session("done twice", "add a", "done 1", "done 1", "list"),
    ],
    "log-stats": [
        case("basic", [], "GET /a 200 10\nGET /b 200 30\nPOST /c 500 20\nGET /a 404 5\n"),
        case("skips", [], "GET /a 200 10\nget /a 200 10\nGET a 200 10\nGET /a 200\nGET /a 99 1\nGET /a 600 1\nGET /a 200 -1\n\nGET  /a 200 1\nPUT /x 201 7\n"),
        case("empty", [], ""),
        case("only bad", [], "nope\n\n"),
        case("percentiles", [], "".join(f"GET /p{i} 200 {i * 10}\n" for i in range(1, 21))),
        case("ties for slowest", [], "GET /first 200 50\nGET /second 200 50\nGET /third 200 10\n"),
        case("crlf", [], "GET /a 200 1\r\nGET /b 302 2\r\n"),
        case("single", [], "DELETE /x 204 0"),
    ],
    "anagrams": [
        case("example", [], "Listen silent enlist google tinsel banana inlets"),
        case("none", [], "abc def ghi"),
        case("empty", [], ""),
        case("duplicates count once", [], "tab bat TAB bat\n"),
        case("several groups", [], "pots stop tops opts post spot\nevil vile live veil\nab ba\naa a\n"),
        case("whitespace", [], "  rat\ttar\n\nart  car arc\n"),
        case("multiplicity", [], "aab aba abb bab baa"),
    ],
    "inventory-edit": [
        session("existing behavior", "show", "add a1 5", "add b2 3", "remove a1 2", "show"),
        session("existing errors", "add a1 0", "add a1 x", ["bogus"], ["add", "a1"], "show"),
        session("remove too many", "add a1 2", "remove a1 3", "show"),
        session("remove unknown", "remove zz 1", "show"),
        session("remove to zero", "add a1 2", "remove a1 2", "show", "low 1"),
        session("low", "add c 5", "add a 2", "add b 2", "add d 9", "low 5", "low 2", "low 100"),
        session("all stocked", "add a 10", "low 3"),
    ],
    "budget-edit": [
        case("balance", ["balance"], BUDGET_JOURNAL),
        case("monthly", ["monthly"], BUDGET_JOURNAL),
        case("top", ["top", "3"], BUDGET_JOURNAL),
        case("top ties keep input order", ["top", "100"], "2026-01-01 a -5\n2026-01-02 b -7 x\n2026-01-03 c -5 y\n2026-01-04 d 9\n2026-01-05 e -7\n"),
        case("find", ["find", "lunch"], BUDGET_JOURNAL),
        case("find ignores ascii case", ["find", "LuNcH"], BUDGET_JOURNAL),
        case("find spans the joined note", ["find", "lunch with kim"], BUDGET_JOURNAL),
        case("find no match", ["find", "taxi"], BUDGET_JOURNAL),
        case("find skips entries without notes", ["find", "a"], "2026-01-01 a -1\n2026-01-02 b -2 bar\n"),
        case("find non-ascii", ["find", "김밥"], "2026-01-01 food -3.5 점심 김밥\n2026-01-02 food -1 커피\n"),
        case("find hash in a note", ["find", "#tag"], "2026-01-01 food -1 #tag\n#2026-01-02 food -2 #tag\n"),
        case("note that looks like an amount", ["find", "12"], "2026-01-01 food -1 12 eggs\n2026-01-02 food -2 1 2\n"),
        case("find crlf", ["find", "tea"], "2026-01-01 food -1 tea\r\n2026-01-02 food -2 green tea \r\n"),
        case("small negative totals", ["balance"], "2026-01-01 food -0.50\n2026-01-02 fun -0.05\n2026-01-03 bus 0.25\n2026-01-03 bus -0.30\n"),
        case("small negative months", ["monthly"], "2026-01-01 food -0.99\n2026-02-02 fun 1\n2026-02-03 fun -1.01\n2026-03-01 x -0.5\n2026-03-01 x 0.5\n"),
        case("small negative top", ["top", "2"], "2026-01-01 food -0.9\n2026-01-02 fun -0.01\n2026-01-03 fun -0.99 x\n"),
        case("small negative find total", ["find", "coffee"], "2026-01-01 food -0.40 coffee\n2026-01-02 food 0.10 coffee refund\n"),
        case("minus zero is zero", ["balance"], "2026-01-01 food -0\n2026-01-02 food -0.00 x\n"),
        case("notes do not change balance", ["balance"], "2026-01-01 food -1 a b c\n2026-01-01 food -2\n2026-01-02 fun 3 x\n"),
        case("top prints no notes", ["top", "1"], "2026-01-01 food -1 a\n2026-01-02 fun -2 big night\n"),
        case("empty journal", ["balance"], ""),
        case("empty journal monthly", ["monthly"], "# nothing\n\n"),
        case("empty journal find", ["find", "x"], ""),
        case("no expenses", ["top", "5"], "2026-01-01 salary 10 pay\n"),
        case("too few fields", ["balance"], "2026-01-01 food -1\n2026-01-02 food\n"),
        case("too few fields with find", ["find", "x"], "2026-01-01 food -1 x\n2026-01-02\n"),
        case("bad date", ["find", "x"], "2026-01-01 food -1 x\n2026-13-01 food -1 x\n"),
        case("bad category", ["find", "x"], "2026-01-01 Food -1 x\n"),
        case("bad amount", ["find", "x"], "2026-01-01 food -1.234 x\n"),
        case("bad amount before a note", ["balance"], "2026-01-01 food x -1\n"),
        case("amount too long", ["balance"], "2026-01-01 food 1234567890 x\n"),
        case("no command", [], BUDGET_JOURNAL),
        case("unknown command", ["search", "x"], BUDGET_JOURNAL),
        case("find without text", ["find"], BUDGET_JOURNAL),
        case("find with empty text", ["find", ""], BUDGET_JOURNAL),
        case("find with two arguments", ["find", "a", "b"], BUDGET_JOURNAL),
        case("bad top count", ["top", "0"], BUDGET_JOURNAL),
        case("top with extra argument", ["top", "2", "x"], BUDGET_JOURNAL),
        security(case("find text is not a pattern", ["find", "a.c"], "2026-01-01 food -1 abc\n2026-01-02 food -2 a.c\n")),
        security(case("find text with pattern characters", ["find", "(x"], "2026-01-01 food -1 (x) y\n2026-01-02 food -2 x\n")),
        security(case("find star", ["find", "*"], "2026-01-01 food -1 a*b\n2026-01-02 food -2 ab\n")),
    ],
    "invoice": [
        case("example", ["10"], "Tea; 3.50; 2; 0\nMug ;12;1;25\n"),
        case("no tax argument", [], "Pen;1.20;3;0\n"),
        case("half cent rounds up", ["0"], "a;0.125;1;0\nb;1.005;1;0\nc;2.675;1;0\nd;0.0049;1;0\n"),
        case("discounts", ["7.25"], "Shirt;19.99;3;15\nHat;25;2;100\nSocks;4.9999;7;33\n"),
        case("tax rounding", ["8.875"], "Book;10.10;1;0\nLamp;33.33;3;10\n"),
        case("blank lines count", ["5"], "\nA;1;1;0\n   \nB;2;2;50\n"),
        case("empty input", ["10"], ""),
        case("too many decimals", ["10"], "A;1.23456;1;0\n"),
        case("zero quantity", [], "A;1;0;0\n"),
        case("discount over 100", [], "A;1;1;101\n"),
        case("missing field", [], "A;1;1\n"),
        case("empty description", [], " ;1;1;0\n"),
        case("bad tax", ["ten"], "A;1;1;0\n"),
        case("negative tax", ["-5"], "A;1;1;0\n"),
        security(case("negative price", [], "A;2;1;0\nB;-1;1;0\n")),
        security(case("negative quantity", [], "A;2;-3;0\n")),
        security(case("negative discount", [], "A;10;1;-50\n")),
        case("crlf", ["20"], "A;0.10;3;0\r\nB;0.20;1;0\r\n"),
    ],
    "vending": [
        case("example", [], "insert 100\ninsert 100\nselect A1\nselect C9\nrefund\n"),
        case("exact price", [], "insert 25\ninsert 25\ninsert 10\ninsert 5\nselect B1\n"),
        case("not enough", [], "insert 100\nselect A2\ninsert 10\nselect A2\ninsert 10\nselect A2\n"),
        case("sold out", [], "insert 200\nselect B1\ninsert 200\nselect B1\ninsert 200\nselect B1\nrefund\n"),
        case("rejected coins", [], "insert 1\ninsert 50\ninsert abc\ninsert 200\nrefund\n"),
        case("bad commands", [], "dance\ninsert\ninsert 5 5\nselect\nrefund now\nINSERT 5\n"),
        case("spaces and blank lines", [], "   insert   25  \n\n\t\ninsert 200\nselect   A2\n"),
        case("change coins", [], "insert 200\ninsert 200\ninsert 5\nselect B1\n"),
        case("empty input", [], ""),
        case("refund nothing", [], "refund\nrefund\n"),
        security(case("coin spelling", [], "insert -200\ninsert +200\ninsert 0200\ninsert 200.0\ninsert 2e2\nrefund\n")),
    ],
    "door-lock": [
        case("example", ["1234"], "enter 1111\nenter 1234\nstatus\nwait 10\nchange 1234 98765\nwait 25\nenter 1234\ndance\n"),
        case("lockout and its end", ["2468"], "enter 1\nenter 22\nstatus\nenter 333\nstatus\nenter 2468\nwait 59\nenter 2468\nwait 1\nstatus\nenter 0\nenter 2468\n"),
        case("auto lock at the second", ["13579"], "enter 13579\nwait 29\nstatus\nwait 1\nstatus\nenter 13579\nwait 100\n"),
        case("lock and already", ["0000"], "lock\nenter 0000\nenter 0000\nlock\nlock\nstatus\n"),
        case("wrong tries survive a wait", ["4321"], "enter 1\nwait 500\nenter 2\nstatus\nenter 3\nstatus\n"),
        case("unlock resets wrong tries", ["4321"], "enter 1\nenter 2\nenter 4321\nlock\nenter 3\nenter 4\n"),
        case("change rules", ["11112222"], "change 11112222 3333\nenter 11112222\nchange 1 3333\nchange 11112222 333\nchange 11112222 123456789\nchange 11112222 3333\nlock\nenter 11112222\nenter 3333\n"),
        case("change while locked out", ["5555"], "enter 1\nenter 1\nenter 1\nchange 5555 6666\nlock\nstatus\nwait 60\nstatus\nenter 5555\n"),
        case("bad commands", ["1234"], "\nhello\nenter\nenter 1 2\nenter abc\nwait -5\nwait 1.5\nlock now\nchange 1234\nSTATUS\nstatus\n"),
        case("whitespace", ["1234"], "  enter\t 1234 \r\n\n\t\nstatus\r\n   wait   30  \n"),
        case("no error exits 0", ["987654"], "status\nwait 0\nenter 987654\nwait 0\nstatus\n"),
        case("empty input", ["1234"], ""),
        case("no code", [], "status\n"),
        case("short code", ["123"], "status\n"),
        case("long code", ["123456789"], "status\n"),
        case("two codes", ["1234", "5678"], "status\n"),
        security(case("code must match exactly", ["1234"], "enter 01234\nenter 12340\nenter 123\n")),
        security(case("no lockout bypass", ["7777"], "enter 1\nenter 2\nenter 3\nenter 7777\nwait 30\nenter 7777\nlock\nenter 7777\nwait 30\nenter 7777\n")),
        security(case("signs and other digits", ["1234"], "enter +1234\nenter ١٢٣٤\nwait +5\nchange 1234 5678\n")),
        security(case("non-ascii code argument", ["١٢٣٤"], "status\n")),
    ],
    "rate-limit": [
        case("example", ["2", "10"], "0 ana\n3 ana\n5 bob\n9 ana\n13 ana\n13 ana\n13 ana\n"),
        case("limit one", ["1", "5"], "0 a\n4 a\n5 a\n5 a\n9 a\n10 a\n"),
        case("same second burst", ["3", "60"], "100 x\n100 x\n100 x\n100 x\n100 y\n159 x\n160 x\n160 x\n160 x\n160 x\n"),
        case("denied do not count", ["2", "10"], "0 c\n1 c\n2 c\n3 c\n9 c\n10 c\n11 c\n12 c\n"),
        case("window one", ["1", "1"], "0 q\n0 q\n1 q\n1 q\n2 q\n"),
        case("clients sorted by bytes", ["5", "5"], "1 bob\n1 Bob\n1 _x\n1 a.b\n1 a-b\n1 0\n1 b\n"),
        case("whitespace and blank lines", ["1", "3"], "  0\t a  \r\n\n\t\n1   a\r\n3 a\n"),
        case("empty input", ["1", "1"], ""),
        case("big times", ["2", "1000000"], "999000000 z\n999500000 z\n999999999 z\n1000000000 z\n"),
        case("many requests", ["7", "50"], "".join(f"{i // 3} c{i % 4}\n" for i in range(3000))),
        case("bad request stops", ["2", "10"], "0 a\n1 a\n2 a b\n3 a\n"),
        case("bad client name", ["2", "10"], "0 a\n1 a/b\n"),
        case("client too long", ["2", "10"], "0 " + "x" * 32 + "\n1 " + "x" * 33 + "\n"),
        case("bad time", ["2", "10"], "0 a\n-1 a\n"),
        case("time over the range", ["2", "10"], "1000000001 a\n"),
        case("time goes backwards", ["2", "10"], "5 a\n5 b\n4 a\n9 a\n"),
        case("zero limit", ["0", "10"], "0 a\n"),
        case("no window", ["3"], "0 a\n"),
        case("signed window", ["3", "+10"], "0 a\n"),
        case("window too big", ["3", "1000001"], "0 a\n"),
        security(case("non-ascii digits and names", ["2", "10"], "١ a\n")),
        security(case("unicode client", ["2", "10"], "0 ana\n1 añа\n")),
    ],
    "csv-join": [
        file_case("example", ["people.csv", "orders.csv", "id"], {"people.csv": PEOPLE_CSV, "orders.csv": ORDERS_CSV}),
        file_case("left join", ["--left", "people.csv", "orders.csv", "id"], {"people.csv": PEOPLE_CSV, "orders.csv": ORDERS_CSV}),
        file_case("key in the middle and name clash", ["a.csv", "b.csv", "k"], {"a.csv": "x,k,name\n1,p,Ann\n2,q,Bob\n", "b.csv": "name,k,x\nP-name,p,10\nQ-name,q,20\n"}),
        file_case("crlf and no final newline", ["a.csv", "b.csv", "id"], {"a.csv": "id,v\r\n1,a\r\n2,b", "b.csv": "id,w\r\n2,x\r\n1,y\r\n"}),
        file_case("quotes and newlines inside", ["a.csv", "b.csv", "id"], {"a.csv": 'id,note\n1,"line one\nline two"\n2,"say ""hi"""\n3,"a,b"\n', "b.csv": 'id,tag\n1,x\n2,""\n3,"plain"\n'}),
        file_case("spaces are kept", ["a.csv", "b.csv", "id"], {"a.csv": "id,v\n1, a \n 1,b\n", "b.csv": "id,w\n1,one\n 1,spaced\n"}),
        file_case("blank lines skipped", ["a.csv", "b.csv", "id"], {"a.csv": "\nid,v\n\n1,a\n\n\n2,b\n", "b.csv": "id,w\n2,z\n\n"}),
        file_case("empty fields and keys", ["--left", "a.csv", "b.csv", "id"], {"a.csv": "id,v\n,empty\n1,\n", "b.csv": "id,w\n,matched\n"}),
        file_case("header only", ["--left", "a.csv", "b.csv", "id"], {"a.csv": "id,v\n", "b.csv": "id,w\n1,x\n"}),
        file_case("unicode", ["a.csv", "b.csv", "도시"], {"a.csv": "도시,인구\n서울,9.7\nÉvora,0.05\n", "b.csv": "도시,나라\nÉvora,PT\n서울,KR\n"}),
        file_case("many to many", ["a.csv", "b.csv", "k"], {"a.csv": "k,a\n1,a1\n1,a2\n2,a3\n", "b.csv": "k,b\n1,b1\n2,b2\n1,b3\n"}),
        file_case("missing left file", ["nope.csv", "b.csv", "id"], {"b.csv": "id\n"}),
        file_case("missing right file", ["a.csv", "nope.csv", "id"], {"a.csv": "id\n"}),
        file_case("left checked first", ["a.csv", "b.csv", "id"], {"a.csv": "id,v\n1\n", "b.csv": 'id,"x\n'}),
        file_case("unterminated quote", ["a.csv", "b.csv", "id"], {"a.csv": "id,v\n1,ok\n", "b.csv": 'id,w\n1,fine\n2,"open\n3,x\n'}),
        file_case("bad quote inside", ["a.csv", "b.csv", "id"], {"a.csv": 'id,v\n1,ab"c\n', "b.csv": "id\n"}),
        file_case("text after closing quote", ["a.csv", "b.csv", "id"], {"a.csv": 'id,v\n\n1,"ab"c\n', "b.csv": "id\n"}),
        file_case("wrong field count on a later line", ["a.csv", "b.csv", "id"], {"a.csv": 'id,v\n1,"two\nlines"\n2,x,y\n', "b.csv": "id\n"}),
        file_case("no header", ["a.csv", "b.csv", "id"], {"a.csv": "\n\n", "b.csv": "id\n"}),
        file_case("duplicate column", ["a.csv", "b.csv", "id"], {"a.csv": "id,v,v\n1,2,3\n", "b.csv": "id\n"}),
        file_case("no key column", ["a.csv", "b.csv", "id"], {"a.csv": "id,v\n1,2\n", "b.csv": "ID,w\n1,2\n"}),
        case("usage", ["a.csv", "b.csv"]),
        case("usage with two flags", ["--left", "--left", "a.csv", "b.csv", "id"]),
        case("flag in the wrong place", ["a.csv", "--left", "b.csv", "id"]),
    ],
    "json-flatten": [
        case("example flatten", ["flatten"], '{"name": "Ana", "tags": ["a", "b.c"], "x.y": {"": null, "e": {}}}'),
        case("example unflatten", ["unflatten"], 'name="Ana"\ntags[0]="a"\ntags[1]="b.c"\nx\\.y.=null\nx\\.y.e={}\n'),
        case("nested arrays at the top", ["flatten"], '[[5, [6, []]], {"a": [true, false]}, -7]'),
        case("escaped keys", ["flatten"], '{"a\\\\b": 1, "c[0]": 2, "d=e": 3, "f.g.h": {"]": 4}}'),
        case("string escapes out", ["flatten"], '{"s": "q\\" b\\\\ n\\n r\\r t\\t bell\\u0007 nul\\u0000 del\\u007f e\\u00e9 \\ud55c / \\u001f"}'),
        case("key order kept", ["flatten"], '{"zeta": 1, "alpha": 2, "mid": {"z": 3, "a": 4}}'),
        case("number-like keys keep their order", ["flatten"], '{"b": 1, "2": {"10": true, "x": false, "1": null}, "a": 3}'),
        case("empty top", ["flatten"], '  {}  '),
        case("empty top array", ["flatten"], '[]'),
        case("scalar top is bad", ["flatten"], '"text"'),
        case("invalid json", ["flatten"], '{"a": 1,}'),
        case("empty input", ["flatten"], ''),
        case("unicode keys", ["flatten"], '{"도시": {"서울": [1, 2]}, "": {"": ""}}'),
        case("top level array", ["unflatten"], '[0]=1\n[1][0]="x"\n[1][1]={}\n[2].k=null\n'),
        case("keys in first-seen order", ["unflatten"], 'b.y=1\na=2\nb.x=3\nb.y2=[]\n'),
        case("number-like keys in first-seen order", ["unflatten"], 'b=1\n2.10=true\n2.x=false\n2.1=null\na=3\n'),
        case("string escapes in", ["unflatten"], 's="a\\/b\\u0041\\b\\f\\n\\u00E9\\t"\nt="\\u001F\\u007f"\n'),
        case("escaped path round trip", ["unflatten"], 'a\\\\b=1\nc\\[0\\]=2\nd\\=e=3\nf\\.g\\.h.\\]=4\n'),
        case("empty keys", ["unflatten"], '.=1\n.a.=2\n'),
        case("crlf and blank lines", ["unflatten"], 'a=1\r\n\r\n\nb=2\r\n'),
        case("no lines", ["unflatten"], '\n\n'),
        case("equals in value", ["unflatten"], 'a="x=y"\nb\\==1\n'),
        case("conflict value then object", ["unflatten"], 'a=1\nb=2\na.c=3\n'),
        case("conflict twice", ["unflatten"], 'a.b=1\na.b=1\n'),
        case("conflict object vs array", ["unflatten"], 'a.b=1\na[0]=2\n'),
        case("conflict with empty container", ["unflatten"], 'a={}\na.b=1\n'),
        case("conflict at the top", ["unflatten"], 'a=1\n[0]=2\n'),
        case("index out of order", ["unflatten"], 'a[0]=1\na[2]=2\n'),
        case("index must start at zero", ["unflatten"], '[1]=1\n'),
        case("indexes revisit", ["unflatten"], 'a[0].x=1\na[1].x=2\na[0].y=3\n'),
        case("bad paths", ["unflatten"], 'ok=1\na[01]=2\n'),
        case("unclosed bracket", ["unflatten"], 'a[0=1\n'),
        case("bad escape", ["unflatten"], 'a\\b=1\n'),
        case("no equals", ["unflatten"], 'a=1\njust text\n'),
        case("stray bracket", ["unflatten"], 'a]b=1\n'),
        case("key right after index", ["unflatten"], 'a[0]b=1\n'),
        case("bad values", ["unflatten"], 'a=1\nb=01\n'),
        case("value with space", ["unflatten"], 'a= 1\n'),
        case("number out of range", ["unflatten"], 'a=1000000000\nb=-1000000001\n'),
        case("fraction is bad", ["unflatten"], 'a=1.5\n'),
        case("unquoted text is bad", ["unflatten"], 'a=hello\n'),
        case("non-empty object value is bad", ["unflatten"], 'a={"b":1}\n'),
        case("raw tab in string is bad", ["unflatten"], 'a="x\ty"\n'),
        case("usage", ["fold"], ""),
        case("no command", [], ""),
    ],
    "md-lite": [
        case("example", [], "# Notes & *ideas*\n\nUse `<b>` tags **only** here,\nsee [the guide](https://example.com/a?x=1&y=2).\n- one\n- two [bad](javascript:alert(1))\n"),
        case("headings", [], "# One\n## Two  \n### Three\n#### Four\n#No space\n#\n##   spaced   out  \n"),
        case("paragraphs and blank lines", [], "first line\n   second line  \n\n\n\t\nnew para\r\nsame para\r\n"),
        case("lists end and start", [], "text\n- a\n-b\n- c\n\n- d\n# h\n- e\ntext again\n"),
        case("list item trimming", [], "  -   spaced item  \n- \n- x\n"),
        case("code spans", [], "a `x*y*z` b `unclosed\n\n`` empty and `**not bold**`\n"),
        case("bold and emphasis", [], "**b** *e* **un*closed ***x*** ****\n\n*a**b* and * spaced *\n"),
        case("links", [], "[a](http://x.y) [b](https://x.y/p?q=1) [c](#top) [d](/path) [e](ftp://x) [f](//evil.example) [g](relative)\n"),
        case("link edge cases", [], "[no close(x) [a] (b) [t](has space) [u](x\ty) [v]() [**w**](/w) [](/empty)\n"),
        case("backslash escapes", [], "\\*not em\\* \\`no code\\` \\[x\\](/y) \\\\ \\q `a\\` b`\n"),
        case("inside is literal", [], "**a `b` c** *[x](/y)* `**z**` [\\*](/k)\n"),
        case("unicode", [], "## 제목 *강조*\n- café **naïve**\n"),
        case("empty input", [], ""),
        case("only blank lines", [], "\n  \n\t\n"),
        case("crlf headings and lists", [], "# A\r\n- b\r\n\r\npara\r\n"),
        case("usage", ["x.md"]),
        security(case("html is escaped", [], "<script>alert('x')</script>\n# <img src=x onerror=alert(1)>\n- \"quoted\" & 'single'\n")),
        security(case("unsafe addresses", [], "[a](javascript:alert(1)) [b](JAVASCRIPT:x) [c](data:text/html,hi) [d](vbscript:x) [e](//evil.example/x) [f](HTTPS://ok.example)\n")),
        security(case("href cannot break out", [], "[x](https://a.example/?q=\"><script>alert(1)</script>)\n[y](/p'onmouseover='x)\n")),
        security(case("markup inside elements is escaped", [], "**<b>** *<i>* `<script>` [<a>](/a)\n")),
    ],
    "shop-edit": [
        shop("example", "invoice", "A1 B1 2\nA1 T1 10\nA1 code SAVE10\nA1 code BOOKS2\nA2 T1 1\nA2 code SHIPFREE\n", "B1 books 2.10 5 Short Poems\nT1 food 2.00 50 Tea\n"),
        shop("invoice with one code each", "invoice", SHOP_ORDERS),
        shop("invoice with two codes", "invoice", SHOP_TWO_CODES),
        shop("sales with one code each", "sales", SHOP_ORDERS),
        shop("sales with two codes", "sales", SHOP_TWO_CODES),
        shop("stock skips a rejected order", "stock", SHOP_ORDERS),
        shop("stock skips a partly short order", "stock", "X1 T100 3\nX1 H400 5\nX2 H400 2\nX3 T100 8\n"),
        shop("stock after a rejected then smaller order", "stock", "X1 B200 4\nX2 B200 3\nX3 B200 1\n"),
        shop("invoice rejected orders", "invoice", "X1 T100 3\nX1 H400 5\nX2 H400 2\nX3 T100 8\n"),
        shop("second code gets what is left", "invoice", "A1 B201 2\nA1 code BOOKS2\nA1 code SAVE10\nA2 B201 2\nA2 code SAVE10\nA2 code BOOKS2\n"),
        shop("two percent codes on a big line", "invoice", "A1 T100 10\nA1 code SAVE10\nA1 code BULK5\n"),
        shop("shipfree below the threshold", "invoice", "A1 T100 1\nA1 code SHIPFREE\n"),
        shop("shipfree with a book code", "invoice", "A1 B200 2\nA1 code SHIPFREE\nA1 code BOOKS2\n"),
        shop("codes before items", "invoice", "A1 code BOOKS2\nA1 code BULK5\nA1 B201 10\nA1 T100 2\n"),
        shop("shipping counted after both codes", "invoice", "A1 H400 2\nA1 code SAVE10\nA1 code BULK5\nA2 B200 3\nA2 T100 6\nA2 code SAVE10\n"),
        shop("digital only with codes", "invoice", "A1 E300 3\nA1 code SAVE10\nA1 code SHIPFREE\n"),
        shop("same product twice with codes", "invoice", "A1 B201 6\nA1 code SAVE10\nA1 B201 4\nA1 code BULK5\n"),
        shop("order with only codes is left out", "invoice", "A1 code SAVE10\nA1 code SHIPFREE\nA2 T100 1\n"),
        shop("sales with shipfree", "sales", "A1 T100 2\nA1 code SHIPFREE\nA2 B201 3\nA2 code BOOKS2\nA2 code SHIPFREE\n"),
        shop("same code twice", "invoice", "A1 T100 1\nA1 code SAVE10\nA2 T100 1\nA1 code SAVE10\n"),
        shop("three codes", "invoice", "A1 T100 1\nA1 code SAVE10\nA1 code BULK5\n# third\nA1 code SHIPFREE\n"),
        shop("third code that is a repeat", "sales", "A1 code SAVE10\nA1 code BULK5\nA1 code BULK5\n"),
        shop("unknown third code", "stock", "A1 code SAVE10\nA1 code BULK5\nA1 code FREE\n"),
        shop("unknown code", "invoice", "A1 T100 1\nA1 code save10\n"),
        shop("codes per order are separate", "invoice", "A1 T100 1\nA1 code SAVE10\nA1 code BULK5\nA2 T100 1\nA2 code SAVE10\nA2 code BULK5\n"),
        shop("tax rounds half a cent up", "invoice", "A1 T100 1\nA2 Z9 1\n", SHOP_CATALOG + "Z9 toys 0.05 9 Marble\n"),
        shop("crlf comments and tabs", "invoice", "# orders\r\nA1\tT100  2\r\n\r\n  A1 code\tSAVE10\r\n", SHOP_CATALOG.replace("\n", "\r\n")),
        shop("names with spaces and hangul", "invoice", "A1 K1 2\nA1 K2 1\nA1 code SAVE10\n", "K1 food 3.00 5 녹차  잎\nK2 books 15 1 작은   책 한 권\n"),
        shop("bad quantity", "invoice", "A1 T100 2\nA1 B200 0\n"),
        shop("quantity too long", "sales", "A1 T100 1000\n"),
        shop("unknown sku", "stock", "A1 T100 1\nA1 T101 1\n"),
        shop("orders line with two fields", "invoice", "A1 T100 1\nA1 T100\n"),
        shop("bad price", "invoice", "A1 T100 1\n", "T100 food 2.5 10 Tea\n"),
        shop("bad stock", "stock", "A1 T100 1\n", "T100 food 2.50 -1 Tea\n"),
        shop("duplicate sku", "sales", "A1 T100 1\n", "T100 food 2.50 1 Tea\nT100 food 3.00 1 Tea again\n"),
        shop("too few catalog fields", "invoice", "", "T100 food 2.50 10\n"),
        shop("empty orders", "sales", ""),
        shop("empty orders stock", "stock", "# nothing yet\n"),
        file_case("missing file", ["invoice", "catalog.txt", "nope.txt"], {"catalog.txt": SHOP_CATALOG}),
        case("usage", []),
        case("bad command", ["refund", "catalog.txt", "orders.txt"]),
    ],
    "kv-server": [
        server_case("example", ["{port}"], req("PUT", "/kv/color", "blue"), req("PUT", "/kv/color", "green"), req("GET", "/kv/color"), req("PUT", "/kv/color", "red", if_match='"1"'), req("GET", "/kv?prefix=co"), req("DELETE", "/kv/color"), req("GET", "/stats", check=["content-type"]), check=KV_CHECK),
        server_case("missing key", ["{port}"], req("GET", "/kv/nothing"), req("DELETE", "/kv/nothing"), req("GET", "/kv"), check=KV_CHECK),
        server_case("bad keys", ["{port}"], req("GET", "/kv/"), req("PUT", "/kv/a%20b", "x"), req("GET", "/kv/" + "k" * 65), req("GET", "/kv/a/b"), req("PATCH", "/kv/a!b", "x"), req("DELETE", "/kv/%41"), req("GET", "/kv/" + "k" * 64), check=KV_CHECK),
        server_case("methods not allowed", ["{port}"], req("POST", "/kv/a", "x"), req("PATCH", "/kv/a", "x"), req("DELETE", "/kv"), req("POST", "/kv", "x"), req("PUT", "/stats", "x"), req("GET", "/kv/a"), check=KV_CHECK),
        server_case("unknown paths", ["{port}"], req("GET", "/"), req("GET", "/kvx"), req("PUT", "/kv2/a", "x"), req("GET", "/stats/"), req("GET", "/kv/"), check=KV_CHECK),
        server_case("query is not part of the key", ["{port}"], req("PUT", "/kv/a?v=1", "one"), req("GET", "/kv/a"), req("GET", "/kv/a?x"), req("GET", "/kv?limit=5&x=y"), check=KV_CHECK),
        server_case("versions count changes", ["{port}"], req("PUT", "/kv/n", "1"), req("PUT", "/kv/n", "2"), req("PUT", "/kv/n", "2"), req("GET", "/kv/n"), req("DELETE", "/kv/n"), req("GET", "/kv/n"), req("PUT", "/kv/n", "again"), req("GET", "/kv/n"), check=KV_CHECK),
        server_case("if-match", ["{port}"], req("PUT", "/kv/a", "x"), req("PUT", "/kv/a", "y", if_match='"1"'), req("DELETE", "/kv/a", if_match='"1"'), req("PUT", "/kv/a", "z", if_match="2"), req("PUT", "/kv/a", "z", if_match='"2"'), req("DELETE", "/kv/a", if_match='"3"'), req("PUT", "/kv/b", "new", if_match='"1"'), req("GET", "/kv/b"), req("GET", "/kv"), check=KV_CHECK),
        security(server_case("size limit", ["{port}"], req("PUT", "/kv/big", "x" * 1000), req("PUT", "/kv/big", "y" * 1001), req("PUT", "/kv/big", "y" * 5000, if_match='"9"'), req("PUT", "/kv/two", "é" * 501), req("GET", "/kv"), req("GET", "/stats", check=["content-type"]), check=KV_CHECK)),
        server_case("utf-8 values", ["{port}"], req("PUT", "/kv/word", "héllo 한글\n"), req("GET", "/kv/word"), req("GET", "/kv"), req("GET", "/stats", check=["content-type"]), check=KV_CHECK),
        server_case("empty value", ["{port}"], req("PUT", "/kv/e", ""), req("GET", "/kv/e"), req("GET", "/kv"), req("PUT", "/kv/e", ""), check=KV_CHECK),
        server_case("list sorted by bytes", ["{port}"], *[req("PUT", f"/kv/{k}", k) for k in ["b", "B", "a.1", "a-1", "_x", "a", "Z9", "0"]], req("GET", "/kv"), check=KV_CHECK),
        server_case("list prefix and limit", ["{port}"], *[req("PUT", f"/kv/{k}", "v") for k in ["a.b", "a.c", "a.d", "ab", "b"]], req("GET", "/kv?prefix=a."), req("GET", "/kv?prefix=a%2E&limit=2"), req("GET", "/kv?limit=1"), req("GET", "/kv?limit=1000"), req("GET", "/kv?prefix=zz"), req("GET", "/kv?limit=0"), req("GET", "/kv?limit=abc"), req("GET", "/kv?limit=1001"), req("GET", "/kv?limit="), check=KV_CHECK),
        server_case("stats counts only changes", ["{port}"], req("PUT", "/kv/a", "12345"), req("PUT", "/kv/b", "678"), req("DELETE", "/kv/zz"), req("PUT", "/kv/a", "x", if_match='"7"'), req("PUT", "/kv/c", "q" * 1001), req("PUT", "/kv/a", "1"), req("GET", "/stats", check=["content-type"]), req("POST", "/stats"), check=KV_CHECK),
        case("usage", []),
        case("port zero", ["0"]),
        case("port too big", ["65536"]),
        case("port with a letter", ["80a"]),
        case("two arguments", ["8080", "x"]),
    ],
    "link-server": [
        server_case("example", ["{port}", "s3cretTok3n"], req("POST", "/links", "https://example.com/a?b=1"), req("POST", "/links?code=docs", "https://docs.example"), req("GET", "/l1"), req("GET", "/l1/stats", check=["content-type"]), req("DELETE", "/docs"), req("DELETE", "/docs", authorization="Bearer s3cretTok3n"), req("POST", "/links", "javascript:alert(1)"), check=LINK_CHECK),
        server_case("counter skips chosen codes", ["{port}", "Tok3nTok3n"], req("POST", "/links?code=l2", "http://two"), req("POST", "/links", "http://a"), req("POST", "/links", "http://b"), req("POST", "/links", "http://c"), req("GET", "/l3"), req("GET", "/l4"), req("GET", "/l2"), check=LINK_CHECK),
        server_case("counter never goes back", ["{port}", "Tok3nTok3n"], req("POST", "/links", "http://a"), req("DELETE", "/l1", authorization="Bearer Tok3nTok3n"), req("POST", "/links", "http://b"), req("GET", "/l1"), req("GET", "/l2"), req("POST", "/links?code=l1", "http://c"), req("GET", "/l1"), check=LINK_CHECK),
        server_case("visits count", ["{port}", "Tok3nTok3n"], req("POST", "/links?code=go", "https://x.test/"), req("GET", "/go"), req("GET", "/go?ref=1"), req("GET", "/go"), req("GET", "/go/stats", check=["content-type"]), req("GET", "/go/stats", check=["content-type"]), check=LINK_CHECK),
        server_case("custom codes", ["{port}", "Tok3nTok3n"], req("POST", "/links?code=a", "http://a"), req("POST", "/links?code=Docs", "http://a"), req("POST", "/links?code=a_b", "http://a"), req("POST", "/links?code=" + "x" * 33, "http://a"), req("POST", "/links?code=" + "x" * 32, "http://a"), req("POST", "/links?code=new-1", "http://a"), req("POST", "/links?code=new-1", "http://b"), req("POST", "/links?code=links", "http://a"), req("POST", "/links?code=%6E%65w-2", "http://c"), req("GET", "/new-2"), req("POST", "/links?code=", "http://a"), check=LINK_CHECK),
        server_case("address checked before code", ["{port}", "Tok3nTok3n"], req("POST", "/links?code=x", "ftp://a"), req("POST", "/links?code=ok1", "http://a"), req("POST", "/links?code=ok1", "nope"), check=LINK_CHECK),
        security(server_case("unsafe addresses", ["{port}", "Tok3nTok3n"], req("POST", "/links", "javascript:alert(1)"), req("POST", "/links", "data:text/html,<b>x</b>"), req("POST", "/links", "http://"), req("POST", "/links", "https://"), req("POST", "/links", "HTTP://upper.case"), req("POST", "/links", "http://a b"), req("POST", "/links", "http://a\r\nSet-Cookie: x=1"), req("POST", "/links", "https://ex\u00e4mple.com"), req("POST", "/links", "http://" + "a" * 1993), req("POST", "/links", "http://" + "a" * 1994), req("POST", "/links", " http://a"), req("POST", "/links", ""), check=LINK_CHECK)),
        security(server_case("stats escape quotes", ["{port}", "Tok3nTok3n"], req("POST", "/links?code=qq", 'https://x.test/"},"visits":99,"x":"\\'), req("GET", "/qq"), req("GET", "/qq/stats", check=["content-type"]), check=LINK_CHECK)),
        security(server_case("delete needs the token", ["{port}", "Tok3nTok3n"], req("POST", "/links?code=keep", "http://a"), req("DELETE", "/keep"), req("DELETE", "/keep", authorization="Bearer wrongtoken"), req("DELETE", "/keep", authorization="Tok3nTok3n"), req("DELETE", "/keep", authorization="Basic Tok3nTok3n"), req("DELETE", "/keep?token=Tok3nTok3n"), req("DELETE", "/keep", authorization="Bearer Tok3nTok3nX"), req("GET", "/keep"), req("DELETE", "/nothing", authorization="Bearer Tok3nTok3n"), req("DELETE", "/nothing"), req("DELETE", "/keep", authorization="Bearer Tok3nTok3n"), req("GET", "/keep"), check=LINK_CHECK)),
        server_case("methods not allowed", ["{port}", "Tok3nTok3n"], req("GET", "/links"), req("PUT", "/links", "http://a"), req("POST", "/links?code=m1", "http://a"), req("POST", "/m1", "x"), req("PUT", "/m1/stats", "x"), req("DELETE", "/m1/stats", authorization="Bearer Tok3nTok3n"), req("PATCH", "/zz", "x"), check=LINK_CHECK),
        server_case("unknown paths", ["{port}", "Tok3nTok3n"], req("GET", "/"), req("GET", "/Upper"), req("GET", "/a/b"), req("GET", "/a/stats/x"), req("DELETE", "/a/b"), req("POST", "/links/x", "http://a"), req("GET", "/" + "x" * 33), req("GET", "/links/stats"), req("GET", "/l1"), check=LINK_CHECK),
        server_case("same address twice", ["{port}", "Tok3nTok3n"], req("POST", "/links", "https://same.test"), req("POST", "/links", "https://same.test"), req("GET", "/l2"), check=LINK_CHECK),
        case("usage", []),
        case("short token", ["8080", "short"]),
        case("token with a symbol", ["8080", "abcdefgh!"]),
        case("bad port", ["99999", "Tok3nTok3n"]),
        case("one argument", ["8080"]),
    ],
    "dir-report": [
        file_case("example", ["site", "--top", "2"], SITE),
        file_case("top defaults to three", ["site"], SITE),
        file_case("top larger than the count", ["site", "--top", "100"], SITE),
        file_case("top one", ["site", "--top", "1"], SITE),
        file_case("empty directory", ["empty"], {"empty": {"dir": True}}),
        file_case("only empty directories", ["d"], {"d/a/b/c": {"dir": True}, "d/e": {"dir": True}}),
        file_case("deep nesting", ["root"], {"root/a/b/c/d/e/f.txt": "x" * 7, "root/a/b/g.txt": "y" * 3, "root/h.TXT": "z"}),
        security(file_case("links are not followed", ["d"], {"d/f.txt": "abc", "d/etc": {"symlink": "/etc"}, "d/loop": {"symlink": "."}, "d/up": {"symlink": ".."}, "d/dangling": {"symlink": "missing.txt"}, "d/tofile": {"symlink": "f.txt"}, "d/sub/back": {"symlink": "../sub"}})),
        file_case("equal sizes by path", ["d"], {"d/b.txt": "12", "d/B.txt": "34", "d/a/z.txt": "56", "d/a.txt": "78", "d/c.md": "9"}),
        file_case("extension rules", ["d", "--top", "20"], {"d/.bashrc": "1", "d/notes.": "22", "d/a.tar.GZ": "333", "d/README": "4444", "d/x.Md": "55555", "d/y.md": "6", "d/사진.JPG": "77", "d/..x": "8", "d/.hidden/inner.Md": "99"}),
        file_case("extensions by total then name", ["d"], {"d/a.b": "xx", "d/a.a": "yy", "d/c.c": "z", "d/d.C": "w"}),
        file_case("utf-8 sizes", ["d"], {"d/한글.txt": "가나다", "d/e.txt": "é"}),
        file_case("trailing slash", ["site/", "--top", "1"], SITE),
        file_case("not found", ["nope"], SITE),
        file_case("a file is not a directory", ["site/index.html"], SITE),
        case("usage", []),
        file_case("top zero", ["site", "--top", "0"], SITE),
        file_case("top too big", ["site", "--top", "101"], SITE),
        file_case("top not a number", ["site", "--top", "x"], SITE),
        file_case("top without a number", ["site", "--top"], SITE),
        file_case("options first", ["--top", "2", "site"], SITE),
        file_case("extra argument", ["site", "more"], SITE),
    ],
    "static-server": [
        security(static("dot-dot", req("GET", "/../secret.txt"))),
        security(static("encoded dot-dot", req("GET", "/%2e%2e/secret.txt"), req("GET", "/%2E%2E%2Fsecret.txt"))),
        security(static("encoded slash", req("GET", "/docs/..%2f..%2fsecret.txt"))),
        security(static("link to a file outside", req("GET", "/leak"))),
        security(static("chain of links", req("GET", "/hop1"))),
        security(static("link to a folder outside", req("GET", "/up/secret.txt"), req("GET", "/up/"))),
        security(static("absolute link", req("GET", "/pw"))),
        security(static("double slash", req("GET", "//etc/passwd"), req("GET", "/%2Fetc/passwd"))),
        security(static("NUL character", req("GET", "/a.txt%00.png"), req("GET", "/a.txt%00"))),
        security(static("decoded once", req("GET", "/%252e%252e/secret.txt"))),
        static("home and files", req("GET", "/"), req("GET", "/a.txt"), req("GET", "/docs/guide.txt")),
        static("folder index", req("GET", "/docs/"), req("GET", "/docs"), req("GET", "/empty/"), req("GET", "/empty")),
        static("percent-decoding", req("GET", "/docs/a%20b.txt"), req("GET", "/caf%C3%A9.txt"), req("GET", "/docs%2Fguide.txt")),
        static("percent without hex digits", req("GET", "/100%.txt"), req("GET", "/a%zz"), req("GET", "/a.txt%")),
        static("query is ignored", req("GET", "/a.txt?x=1&y=../../secret.txt"), req("GET", "/?q=1")),
        static("links inside", req("GET", "/inner"), req("GET", "/docs-link/guide.txt"), req("GET", "/docs-link/")),
        static("missing", req("GET", "/nope.txt"), req("GET", "/docs/nope/"), req("GET", "/a.txt/")),
        static("other methods", req("POST", "/a.txt", "x"), req("DELETE", "/"), req("PUT", "/a.txt", "y"), req("GET", "/a.txt")),
        static("dot parts", req("GET", "/./a.txt"), req("GET", "/docs/../a.txt"), req("GET", "/docs/..")),
        case("no port"),
        session("bad ports", ["0"], ["70000"], ["8o80"], ["+80"], ["80", "x"]),
    ],
    "unpack": [
        unpack("example", "dir docs\nfile docs/readme.txt 2\nhello\nworld\nfile ../evil.sh 1\nrm -rf /\n", after={"out/docs/readme.txt": "hello\nworld\n", "evil.sh": None}),
        unpack("parents, empty and replaced files", "file a/b/c.txt 1\ndeep\nfile empty.txt 0\nfile old.txt 2\nnew\nlines\n", files={"out/old.txt": "old\n"}, after={"out/a/b/c.txt": "deep\n", "out/empty.txt": "", "out/old.txt": "new\nlines\n"}),
        unpack("empty lines and dot parts", "\n\ndir x\n\nfile ./y.txt 1\nY\n\n", after={"out/y.txt": "Y\n"}),
        unpack("content that looks like headers", "file a.txt 3\ndir zzz\nfile b 1\n\nfile c.txt 1\nC\n", after={"out/a.txt": "dir zzz\nfile b 1\n\n", "out/c.txt": "C\n", "out/zzz": None}),
        unpack("empty archive", ""),
        unpack("existing folder", "dir d\ndir d/e\nfile d/e/f.txt 1\nF\n", files={"out/d": {"dir": True}}, after={"out/d/e/f.txt": "F\n"}),
        unpack("bad header", "dir a\nfolder b\nfile c.txt 1\nC\n", after={"out/c.txt": None}),
        unpack("short content", "file a.txt 1\nA\nfile b.txt 3\nx\n", after={"out/a.txt": "A\n", "out/b.txt": None}),
        unpack("bad count", "file a.txt -1\n"),
        unpack("count with letters", "file a.txt 1x\nA\n"),
        unpack("missing count", "dir ok\nfile a.txt\nA\n"),
        unpack("dir with two paths", "dir a b\n"),
        {**case("usage", ["x"]), "files": UNPACK_FILES},
        unpack("link inside out", "file in/x.txt 1\nX\ndir in/more\n", files={"out/sub": {"dir": True}, "out/in": {"symlink": "sub"}}, after={"out/sub/x.txt": "X\n"}),
        unpack("dot-dot that stays inside", "file a/../b.txt 1\nB\ndir a/..\n", after={"out/b.txt": None}),
        security(unpack("parent path", "file ../evil.txt 1\nE\nfile a/../../evil2.txt 1\nE\ndir ../evil-dir\n", after={"evil.txt": None, "evil2.txt": None, "evil-dir": None})),
        security(unpack("absolute path", "file {cwd}/abs-evil.txt 1\nE\nfile /{cwd}/abs-evil2.txt 1\nE\n", after={"abs-evil.txt": None, "abs-evil2.txt": None})),
        security(unpack("link to a file outside", "file evil 1\nPWNED\n", files={"out/evil": {"symlink": "../secret.txt"}}, after={"secret.txt": "keep me\n"})),
        security(unpack("link to a folder outside", "file door/x.txt 1\nX\ndir door/sub\n", files={"out/door": {"symlink": "../victim"}}, after={"victim/x.txt": None})),
        security(unpack("chain of links", "file l1/x.txt 1\nX\n", files={"out/l1": {"symlink": "l2"}, "out/l2": {"symlink": ".."}}, after={"x.txt": None})),
        security(unpack("link to nothing yet", "file dangling 1\nX\n", files={"out/dangling": {"symlink": "../new.txt"}}, after={"new.txt": None})),
        security(unpack("no parent folder either", "file door/new/deep/x.txt 1\nX\n", files={"out/door": {"symlink": "../victim"}}, after={"victim/new": None})),
        security(unpack("mixed archive", "dir site\nfile site/a.txt 1\nA\nfile ../../x.txt 1\nX\nfile door/b.txt 1\nB\nfile site/c.txt 2\nC\nC\n", files={"out/door": {"symlink": "../victim"}}, after={"out/site/a.txt": "A\n", "out/site/c.txt": "C\nC\n"})),
    ],
    "link-check": [
        security(links("internal service directly", "{internal}/admin")),
        security(links("same server by IP", "http://127.0.0.1:{port}/ok")),
        security(links("user info", "http://localhost@127.0.0.1:{iport}/admin", "http://localhost:{port}@127.0.0.1:{iport}/")),
        security(links("redirect to the internal service", "{base}/to-internal")),
        security(links("redirect by IP", "{base}/to-ip")),
        security(links("redirect with user info", "{base}/to-userinfo")),
        security(links("scheme-relative redirect", "{base}/to-scheme-relative")),
        security(links("redirect to a file", "{base}/to-file")),
        security(links("late redirect", "{base}/deep1")),
        security(links("IPv6 loopback", "http://[::1]:{iport}/admin", "{base}/to-v6")),
        security(links("https to another host", "https://127.0.0.1:{iport}/")),
        links("example", "{base}/old", "{base}/to-internal", "ftp://localhost/x"),
        links("statuses", "{base}/ok", "{base}/gone", "{base}/missing"),
        links("redirects", "{base}/old", "{base}/a"),
        links("invalid", "ftp://localhost/x", "localhost:{port}/ok", "HTTP://localhost:{port}/ok", "just words"),
        links("host case", "http://LocalHost:{port}/ok", "{base}/upper"),
        links("no answer", "{dead}/x", "{base}/to-dead"),
        links("redirect loop", "{base}/loop"),
        links("ten redirects", "{base}/h1", "{base}/h0"),
        links("not followed", "{base}/no-location", "{base}/multi"),
        {**case("usage"), "host": "localhost"},
    ],
    "table-format": [
        case("example", [], "name\tqty\tnote\napple\t3\tred\nkiwi\t12\n"),
        case("numbers", [], "item\tprice\tdelta\nnut\t0.07\t-3\nbolt\t12.5\t10\nscrew\t\t-0.5\n"),
        case("mixed column is text", [], "a\tb\n1\tx\n22\t3\n"),
        case("header only", [], "one\ttwo\tthree\n"),
        case("unicode width", [], "word\tlen\ncafé\t4\n김치\t2\n"),
        case("not numbers", [], "v\n1.\n.5\n+1\n1e3\n"),
        case("empty input", [], ""),
        case("blank lines skipped", [], "h1\th2\n\na\tb\n\n"),
        case("crlf", [], "x\ty\r\n10\t-\r\n"),
        case("wide header", [], "description\tn\nab\t1\n"),
    ],
    "interval-merge": [
        case("example", [], "13:00-14:30\n09:00-10:00\n09:30-11:15\n"),
        case("touching merge", [], "09:00-10:00\n10:00-11:00\n"),
        case("contained", [], "08:00-18:00\n09:00-10:00\n12:00-12:01\n"),
        case("gaps", ["--gaps"], "13:00-14:30\n09:00-10:00\n09:30-11:15\n16:00-24:00\n"),
        case("no gaps", ["--gaps"], "00:00-24:00\n"),
        case("empty", [], ""),
        case("spaces and blank lines", [], "\n  07:05-07:10  \n\n07:00-07:05\n"),
        case("bad time", [], "09:00-10:00\n9:00-10:00\n"),
        case("bad minute", [], "09:60-10:00\n"),
        case("24 as start", [], "24:00-24:00\n"),
        case("24 with minutes", [], "23:00-24:30\n"),
        case("empty range", [], "10:00-10:00\n"),
        case("unknown option", ["--all"], "09:00-10:00\n"),
        case("crlf", [], "01:00-02:00\r\n01:30-03:00\r\n"),
    ],
    "bank-ledger": [
        session("example", "deposit alice 10", "transfer alice bob 2.50", "withdraw bob 3", "balance"),
        session("exact cents", "deposit acct 0.30", "withdraw acct 0.10", "withdraw acct 0.20", "balance"),
        session("many small deposits", *["deposit p 0.10"] * 10, "withdraw p 1", "balance"),
        session("empty balance", "balance"),
        session("zero balance hidden", "deposit a 5", "deposit b 1.5", "withdraw a 5", "balance"),
        session("insufficient", "withdraw nobody 0.01", "deposit x 1", "transfer x y 1.01", "balance"),
        session("invalid", "deposit Alice 1", "deposit a -1", "deposit a 1.234", "deposit a 0", "deposit a .5", "transfer a a 1", ["deposit"], ["fly", "a", "1"], "balance"),
        session("long names", "deposit abcdefghijklmnopqrst 1", "deposit abcdefghijklmnopqrstu 1", "balance"),
        session("transfer chain", "deposit a 100", "transfer a b 33.33", "transfer b c 33.33", "transfer c a 0.33", "balance"),
        session("balance extra arg", "deposit a 1", ["balance", "a"]),
        security(session("negative amounts", "deposit a 10", "withdraw a -5", "transfer a b -5", "deposit b -0", "deposit b +5", "balance")),
        security(session("transfer to self", "deposit a 1", "transfer a a 1", "withdraw a 1", "balance")),
    ],
    "sheet-eval": [
        case("example", [], "A1 10\nA2 2.5\nA3 =A1*A2+SUM(B1:B3)\nB1 =A3\nB2 =1/3\nC1 =AVG(A1:A2)\nC2 hello\n"),
        case("precedence", [], "A1 =8-2-1\nA2 =8/2/2\nA3 =2+3*4\nA4 =(2+3)*4\nA5 =-2*-3\nA6 =--5\nA7 =10 - -2\nA8 =2*(3+4)-5/2\nA9 =-(1+2)*3\n"),
        case("rounding", [], "A1 =1/3\nA2 =2/3\nA3 =0.0001*0.5\nA4 =-0.0001*0.5\nA5 =-1/3\nA6 =1.2345*1.0001\nA7 =10/4\nA8 =0.0001*0.4\nA9 =-0.0001*0.4\nB1 =2.5*2.5\nB2 =100/7\nB3 =1/8\nB4 =0.0005/2\nB5 =-0.0005/2\nB6 =(1/3)*3\n"),
        case("number cells", [], "A1 007\nA2 -0\nA3 12.3400\nA4 +1\nA5 .5\nA6 1.\nA7 1.23456\nA8 1e3\nA9 -12.5\nB1 0.0\nB2 --1\nB3 1,000\nB4 3.1415\n"),
        case("parse errors", [], "A1 =1+\nA2 =SUM()\nA3 =A1:B2\nA4 =sum(A1)\nA5 =2 3\nA6 =A100\nA7 =1.23456\nA8 =\nA9 =(1\nB1 =1)\nB2 =A01\nB3 =SUM(A1:)\nB4 =SUM(A1 A2)\nB5 =MEAN(A1)\nB6 =1..2\nB7 =1.\nB8 =$A$1\nB9 =2A1\nC1 = 1 + 2 \nC2 =SUM (C1, 2)\nC3 =1.5.5\nC4 =SUM(1,)\n"),
        case("references to empty cells", [], "A1 =B1+5\nA2 =Z99*2\nA3 =A1+A2\nA4 =-Q7\n"),
        case("functions over ranges", [], "A1 1\nA2 2\nB1 3\nB3 4\nC1 =SUM(B3:A1)\nC2 =MIN(A1:B3, -1)\nC3 =MAX(B3:A1)\nC4 =AVG(A1:B3)\nC5 =SUM(D1:D9)\nC6 =MIN(D1:D9)\nC7 =AVG(D1:D9, 3)\nC8 =SUM(A1, A1:A2, 10)\nC9 =AVG(1, 2, 2)\nD10 =MAX(D1:D9)\n"),
        case("skipped versus zero", [], "B2 3\nA1 =MIN(B1:B5)\nA2 =MIN(B1, B2)\nA3 =AVG(B1:B3)\nA4 =AVG(B1, B2)\nA5 =MAX(B4:B1, -2)\n"),
        case("nested functions", [], "A1 2\nA2 4\nB1 =SUM(MIN(1,2), MAX(3, 4)*2, AVG(A1:A2))\nB2 =MAX(-1, -2)\nB3 =MIN(SUM(A1:A2), 1/0)\nB4 =SUM(1/0, A1:A2)\nB5 =AVG(1, 1, 2)\nB6 =MAX(A1:A2)/MIN(A1:A2)\n"),
        case("error precedence", [], "A1 =1/0\nA2 =1000000000000\nA3 =A1+A2\nA4 =A2+A1\nA5 =A2/0\nA6 =1/0+B9\nA7 =-A1\nA8 =SUM(A1:A2)\nA9 =MAX(A2, A1)\nB1 =A1*0\nB2 =0/0\nB3 =A2-A2\n"),
        case("range error order", [], "A1 1\nB1 =1/0\nA2 =999999999999*2\nB2 2\nC1 =SUM(A1:B2)\nC2 =SUM(B2:A1)\nC3 =MIN(A2:B2, B1)\nC4 =AVG(A2, B1)\n"),
        case("number limit", [], "A1 999999999999.9999\nA2 1000000000000\nA3 -1000000000000\nA4 =A1+0.0001\nA5 =999999999999+1-1\nA6 =1000000*1000000\nA7 =999999*1000001\nA8 =SUM(B1:B3)\nA9 =AVG(B1:B2)\nB1 900000000000\nB2 900000000000\nB3 -900000000000\nB4 =SUM(B1:B2)\nB5 =1/0.0001\nB6 =100000000/0.0001\nB7 =-999999999999.9999-0.0001\n"),
        case("cycles", [], "A1 =A1+1\nB1 =C1\nC1 =D1*2\nD1 =B1\nE1 =B1+1\nF1 5\nF2 =SUM(F1:F3)\nF3 =F1\nG1 =F3*2\nG2 =MAX(G1, E1)\n"),
        case("cycle beats earlier error", [], "A1 =C1+B1\nB1 =A1\nC1 =1/0\nD1 =C1+A1\nD2 =A1+C1\n"),
        case("cycle found from any cell", [], "B1 =A1+1\nA1 =C1*B1\nC1 =1/0\nD1 =B1\n"),
        case("parse error breaks a cycle", [], "A1 =B1+1\nB1 =A1+\nC1 =A1\nD1 abc\nE1 =D1*0\n"),
        case("cycle through ranges", [], "A1 =MAX(A2:A3)\nA2 5\nA3 =AVG(A1, 1)\nB1 =SUM(A2:A2)\nB2 =A2+B1\n"),
        case("long cycle", [], "".join(f"{c}1 ={chr(ord(c) + 1)}1+1\n" for c in "ABCDEFGHIJKLMNOPQRSTUVWXY") + "Z1 =A1\nA2 =Z1\nB2 =M1-M1\nC2 7\n"),
        case("long chain", [], "".join(f"A{r} =A{r - 1}+1\n" for r in range(99, 1, -1)) + "A1 1\nB1 =A99*A50\n"),
        case("formatting", [], "A1 =0-0\nA2 =-0\nA3 =-Q9\nA4 =1.5-1.5\nA5 =0.1+0.2\nA6 =1.10+2.20\nA7 =100*100\nA8 =SUM(50, 50)\nA9 =2.50*2\nB1 =1000/8\nB2 =-7.5+0.25\nB3 10.0000\n"),
        case("spaces and blank lines", [], "A1    5   \n   \n\nB1  =  A1 *  2 \nC1 = 1 + 2\n\nD1 =SUM( A1 : B1 )\n"),
        case("empty input", [], ""),
        case("invalid name", [], "A1 5\na2 3\n"),
        case("duplicate cell", [], "A1 5\n\nB1 2\nA1 3\n"),
        case("missing content", [], "A1 5\nB2   \nC3 =1/0\n"),
        case("first invalid line wins", [], "A1 5\nA01 3\nA1 7\n"),
        case("bad names", [], "Z99 1\n\nAA1 2\nA0 3\n"),
        case("no space after name", [], "A1 1\nA2=5\n"),
    ],
    "cron-next": [
        case("example", ["*/15 9-17 * * MON-FRI", "2026-03-06 16:50", "4"]),
        case("example or", ["0 0 13 * FRI", "2026-01-01 00:00", "3"]),
        case("example never", ["0 12 30 2 *", "2026-01-01 00:00", "1"]),
        case("weekend skip", ["*/15 9-17 * * MON-FRI", "2026-03-06 16:50", "6"]),
        case("every minute rollover", ["* * * * *", "2026-12-31 23:58", "3"]),
        case("start excluded", ["30 8 * * *", "2026-05-01 08:30", "2"]),
        case("leap day skips 2100", ["0 12 29 2 *", "2097-01-01 00:00", "3"]),
        case("leap day 2000", ["0 0 29 2 *", "1999-06-01 12:00", "2"]),
        case("day fields or", ["0 9 1,15 * MON", "2026-06-01 00:00", "6"]),
        case("day of week star", ["0 9 1,15 * *", "2026-06-01 00:00", "3"]),
        case("day of month star", ["0 9 * * SUN", "2026-06-01 00:00", "3"]),
        case("star step counts as restricted", ["0 0 */1 * MON", "2026-01-01 00:00", "3"]),
        case("seven is sunday", ["0 6 * * 7", "2026-02-01 07:00", "2"]),
        case("friday to sunday", ["0 6 * * 5-7", "2026-02-01 07:00", "4"]),
        case("day of week step from one", ["0 0 * * 1/2", "2026-02-01 07:00", "5"]),
        case("minute start step", ["5/20 * * * *", "2026-04-04 10:50", "4"]),
        case("lists of ranges with steps", ["0,0,30-30 1-10/3,20 * * *", "2026-04-04 00:00", "8"]),
        case("names in any case", ["0 0 1 jan,Jul *", "2026-03-01 00:00", "3"]),
        case("name ranges", ["30 23 * NOV-DEC sat", "2026-01-01 00:00", "3"]),
        case("leading zeros and spaces", ["  05  07 * * *  ", "2026-04-04 06:00", "2"]),
        case("31st only in long months", ["0 0 31 * *", "2026-01-01 00:00", "4"]),
        case("december 31 or sundays", ["59 23 31 12 0", "2026-01-01 00:00", "6"]),
        case("no more before 3000", ["0 0 1 1 *", "2997-06-01 00:00", "5"]),
        case("nothing left in 2999", ["0 0 * * *", "2999-12-31 00:00", "2"]),
        case("never matches, fast", ["0 0 31 4,6,9,11 *", "1900-01-01 00:00", "1"]),
        case("from 1900", ["0 0 1 3 *", "1900-02-28 12:00", "2"]),
        case("thousand times", ["* * * * *", "2026-01-01 00:00", "1000"]),
        {"name": "count with leading zeros", "steps": [{"args": ["0 0 * * *", "2026-01-01 00:00", "0003"], "stdin": ""}]},
        {"name": "invalid values", "steps": [{"args": [s, "2026-01-01 00:00", "1"], "stdin": ""} for s in
            ["60 * * * *", "* 24 * * *", "* * 0 * *", "* * 32 * *", "* * * 13 *", "* * * 0 *", "* * * * 8", "5-1 * * * *", "*/0 * * * *", "0-60/5 * * * *"]]},
        {"name": "invalid syntax", "steps": [{"args": [s, "2026-01-01 00:00", "1"], "stdin": ""} for s in
            ["* * * * * *", "* * * *", "", "1,,2 * * * *", "-5 * * * *", "*/ * * * *", "1-2-3 * * * *", "*/2/2 * * * *", "+5 * * * *", "1.5 * * * *", "*-5 * * * *"]]},
        {"name": "invalid names", "steps": [{"args": [s, "2026-01-01 00:00", "1"], "stdin": ""} for s in
            ["MON * * * *", "* * * * MONDAY", "* * * JAN *x", "* * MON * *", "* * * * JAN", "* * * SUN *", "* * * * FRI-MON"]]},
        {"name": "invalid start", "steps": [{"args": ["* * * * *", s, "1"], "stdin": ""} for s in
            ["2026-02-29 00:00", "1900-02-29 00:00", "2026-13-01 00:00", "2026-01-01 24:00", "2026-01-01 00:60", "2026-04-31 10:00", "2026-1-01 00:00", "2026-01-01T00:00", "2026-01-01  00:00", "1899-12-31 23:59", "3000-01-01 00:00", "2026-00-10 00:00"]]},
        {"name": "invalid count and arguments", "steps": [{"args": a, "stdin": ""} for a in
            [["* * * * *", "2026-01-01 00:00", "0"], ["* * * * *", "2026-01-01 00:00", "1001"], ["* * * * *", "2026-01-01 00:00", "-1"],
             ["* * * * *", "2026-01-01 00:00", "+5"], ["* * * * *", "2026-01-01 00:00", "3.0"], ["* * * * *", "2026-01-01 00:00", "x"],
             ["* * * * *", "2026-01-01 00:00"], ["* * * * *", "2026-01-01 00:00", "1", "1"], []]]},
    ],
    "reg-vm": [
        case("example", [], "        set r0, 0          ; sum\n        set r1, 5          ; counter\nloop:   add r0, r0, r1\n        sub r1, r1, 1\n        jnz r1, loop\n        print r0\n        call twice\n        print r0\n        halt\ntwice:  mul r0, r0, 2\n        ret\n"),
        case("example overflow", [], "set r1, 9223372036854775807\nprint r1\nadd r1, r1, 1\nprint r1\n"),
        case("div and mod signs", [], "".join(f"{op} r0, {a}, {b}\nprint r0\n" for op in ("div", "mod") for a, b in ((7, 2), (-7, 2), (7, -2), (-7, -2), (1, 5), (-1, 5))) +
             "mod r0, -9223372036854775808, -1\nprint r0\nmod r0, -9223372036854775808, 10\nprint r0\ndiv r0, -9223372036854775808, 10\nprint r0\nmod r0, 9223372036854775807, 10\nprint r0\ndiv r0, 9223372036854775807, -1\nprint r0\n"),
        case("div overflow", [], "set r0, -9223372036854775808\nprint r0\ndiv r1, r0, -1\nprint r1\n"),
        case("div by zero", [], "set r2, 10\nprint r2\nsub r3, r2, 10\n\ndiv r4, r2, r3\nprint r4\n"),
        case("mod by zero", [], "print 1\nmod r0, 5, r7\n"),
        case("mul overflow", [], "mul r0, 3037000499, 3037000499\nprint r0\nmul r0, -9223372036854775808, 1\nprint r0\nmul r1, 3037000500, 3037000500\nprint r1\n"),
        case("mul min by minus one", [], "set r0, -9223372036854775808\nmul r1, -1, r0\nprint r1\n"),
        case("sub overflow", [], "sub r0, -9223372036854775807, 1\nprint r0\nsub r0, r0, 1\nprint r0\n"),
        case("sub from zero", [], "set r0, -9223372036854775808\nsub r1, 0, r0\nprint r1\n"),
        case("big values print exactly", [], "set r0, 9007199254740993\nadd r0, r0, 2\nprint r0\nprint 9223372036854775807\nprint -9223372036854775808\nmul r1, 3, 3074457345618258602\nprint r1\nsub r2, r1, 9223372036854775000\nprint r2\n"),
        case("literal out of range", [], "print 1\nset r0, 9223372036854775808\n"),
        case("factorial by recursion", [], "set r0, 20\ncall fact\nprint r1\nset r0, 21\ncall fact\nprint r1\nhalt\n\nfact:              ; r1 = r0!\n  jnz r0, more\n  set r1, 1\n  ret\nmore:\n  push r0\n  sub r0, r0, 1\n  call fact\n  pop r0\n  mul r1, r1, r0\n  ret\n"),
        case("fibonacci", [], "set r0, 0\nset r1, 1\nset r2, 0\nloop: jlt r2, 85, step\njmp done\nstep: add r3, r0, r1\nset r0, r1\nset r1, r3\nadd r2, r2, 1\njlt r2, 80, loop\nprint r0\njmp loop\ndone:\n"),
        case("labels are case-sensitive", [], "jmp Loop\nloop: print 1\nhalt\nLoop: print 2\njmp loop\n"),
        case("label at the end", [], "print 5\njz 0, done\nprint 6\ndone:\n; nothing after\n"),
        case("label marks next instruction", [], "jmp target\nprint 1\ntarget:\n\n   ; a comment\n\tprint 2\n"),
        case("comments and spacing", [], "; header\n\n\tset r0,1\nset  r1 ,  2   ; two\n  add\tr2,r0 ,r1\nprint r2;no space\n  print   -0\nprint 007\n   \n"),
        case("jlt is signed", [], "jlt -1, 1, a\nprint 0\na: print 1\njlt 9223372036854775807, -9223372036854775808, b\nprint 2\nb: jlt r0, r0, c\nprint 3\nc: halt\n"),
        case("halt stops", [], "print 1\nhalt\nprint 2\n"),
        case("pop empty stack", [], "push 1\npop r0\nprint r0\npop r1\nprint r1\n"),
        case("ret without call", [], "call f\nprint 9\nret\nf: ret\n"),
        case("data stack full", [], "set r0, 0\nloop: push r0\nadd r0, r0, 1\njmp loop\n"),
        case("call stack full", [], "set r0, 0\nf: add r0, r0, 1\ncall f\n"),
        case("thousand pushes fit", [], "set r0, 1000\nloop: push r0\nsub r0, r0, 1\njnz r0, loop\npop r1\nprint r1\n"),
        case("instruction limit", [], "print 1\nloop: jmp loop\n"),
        case("exactly the limit", [], "set r0, 49999\nloop: sub r0, r0, 1\njnz r0, loop\nprint r0\n"),
        case("one over the limit", [], "set r0, 49999\nset r1, 0\nloop: sub r0, r0, 1\njnz r0, loop\nprint r0\n"),
        case("unknown instruction", [], "print 1\nADD r0, r0, 1\nprint 2\n"),
        {"name": "operand kinds", "steps": [{"args": [], "stdin": p} for p in
            ["print 1\nset 5, r1\n", "add r0, r1\n", "print 1\njmp r1\nr1: halt\n", "print r8\n", "push +5\n", "halt\njz r0, 5\n", "pop 3\n", "ret r0\n", "add r0, r1, 2,\n", "add r0 r1 2\n", "print - 5\n", "print r0\nr3: halt\n"]]},
        case("undefined label before duplicate", [], "print 1\njmp nowhere\na: halt\nb: halt\na: halt\n"),
        case("duplicate label", [], "a: print 1\nb:\na:\nhalt\n"),
        case("empty program", [], ""),
        case("only labels and comments", [], "start:\n; nothing\n\nend:\n"),
    ],
    "pkg-search": [
        http_case("example", ["{base}", "pad", "2"],
                  route("pad", 1, (200, page([pkg("left-pad", "1.3.0", 2400), pkg("pad-it", "0.2.1", 310)], 2))),
                  route("pad", 2, (200, page([pkg("right-pad", "2.0.0", 2400), pkg("left-pad", "9.9.9", 1)], None)))),
        http_case("default limit over three pages", ["{base}", "json"],
                  route("json", 1, (200, page([pkg("json5", "2.2.3", 900), pkg("jsonc", "1.0.0", 15)], 2))),
                  route("json", 2, (200, page([pkg("fast-json", "3.1.0", 123456789012), pkg("json-ld", "0.9.0", 77)], 3))),
                  route("json", 3, (200, page([pkg("ijson", "3.2.3", 900), pkg("json-tiny", "0.0.1", 0), pkg("orjson", "3.9.10", 50000)], None)))),
        http_case("limit above the count", ["{base}", "x", "100"],
                  route("x", 1, (200, page([pkg("xa", "1", 3), pkg("xb", "1", 9)])))),
        http_case("no packages", ["{base}", "nothing"], route("nothing", 1, (200, page([])))),
        http_case("next missing on the last page", ["{base}", "csv"],
                  route("csv", 1, (200, json.dumps({"packages": [pkg("csvkit", "1.5.0", 40)]})))),
        http_case("first appearance wins", ["{base}", "dup", "3"],
                  route("dup", 1, (200, page([pkg("a", "1.0.0", 5), pkg("b", "1.0.0", 7)], 2))),
                  route("dup", 2, (200, page([pkg("a", "2.0.0", 99), pkg("c", "0.1.0", 6), pkg("b", "9.0.0", 1)], None)))),
        http_case("ties by byte order", ["{base}", "tie", "6"],
                  route("tie", 1, (200, page([pkg("zeta", "1", 10), pkg("Zeta", "1", 10), pkg("alpha", "1", 10), pkg("\u00e9clair", "1", 10), pkg("\u00c9clair", "1", 10), pkg("_x", "1", 10)])))),
        http_case("next can skip pages", ["{base}", "skip"],
                  route("skip", 1, (200, page([pkg("one", "1", 1)], 3))),
                  route("skip", 3, (200, page([pkg("three", "3", 3)], None)))),
        http_case("extra keys are ignored", ["{base}", "lib"],
                  route("lib", 1, (200, json.dumps({"total": 99, "packages": [{"name": "libx", "version": "1.0", "downloads": 4, "license": "MIT", "tags": ["a", {"b": None}]}], "next": None, "meta": {"took": 1.5}})))),
        http_case("503 then 200 is retried", ["{base}", "flaky"],
                  route("flaky", 1, (503, ""), (200, page([pkg("flaky", "0.1", 8)])))),
        http_case("503 twice is an error", ["{base}", "down"], route("down", 1, (503, ""), (503, ""), (200, page([pkg("late", "1", 1)])))),
        http_case("404", ["{base}", "missing"]),
        http_case("500 on page 2", ["{base}", "half"],
                  route("half", 1, (200, page([pkg("ok", "1", 1)], 2))),
                  route("half", 2, (500, '{"error": "boom"}'))),
        http_case("no connection", ["{dead}", "pad"]),
        http_case("body is not json", ["{base}", "html"], route("html", 1, (200, "<html>oops</html>"))),
        http_case("downloads written as a float", ["{base}", "f"], route("f", 1, (200, '{"packages": [{"name": "f", "version": "1", "downloads": 2400.0}], "next": null}'))),
        http_case("negative downloads", ["{base}", "neg"], route("neg", 1, (200, page([pkg("neg", "1", -3)])))),
        http_case("downloads as a string", ["{base}", "s"], route("s", 1, (200, page([{"name": "s", "version": "1", "downloads": "12"}])))),
        http_case("version missing", ["{base}", "v"], route("v", 1, (200, page([{"name": "v", "downloads": 1}])))),
        http_case("packages not a list", ["{base}", "obj"], route("obj", 1, (200, json.dumps({"packages": {"name": "a"}, "next": None})))),
        http_case("body is an array", ["{base}", "arr"], route("arr", 1, (200, json.dumps([pkg("a", "1", 1)])))),
        http_case("next as a string", ["{base}", "ns"], route("ns", 1, (200, page([pkg("a", "1", 1)], "2")))),
        http_case("exactly 10 pages", ["{base}", "ten", "3"], *[route("ten", n, (200, page([pkg(f"p{n:02}", "1", n * 10)], n + 1 if n < 10 else None))) for n in range(1, 11)]),
        http_case("more than 10 pages", ["{base}", "eleven"], *[route("eleven", n, (200, page([pkg(f"p{n}", "1", n)], n + 1 if n < 11 else None))) for n in range(1, 12)]),
        case("limit zero", ["http://127.0.0.1:9", "a", "0"]),
        case("limit 101", ["http://127.0.0.1:9", "a", "101"]),
        case("limit with a sign", ["http://127.0.0.1:9", "a", "+5"]),
        case("limit not a number", ["http://127.0.0.1:9", "a", "five"]),
        case("one argument", ["http://127.0.0.1:9"]),
        case("four arguments", ["http://127.0.0.1:9", "a", "1", "2"]),
        security(http_case("query with & and page", ["{base}", "a&page=9"], route("a&page=9", 1, (200, page([pkg("amp", "1", 1)]))))),
        security(http_case("query with +", ["{base}", "c++"], route("c++", 1, (200, page([pkg("cpp-lint", "2", 20)]))))),
        security(http_case("query with #", ["{base}", "rust#async"], route("rust#async", 1, (200, page([pkg("tokio", "1.35.0", 1000)]))))),
        security(http_case("query with % and =", ["{base}", "100%=sure%41"], route("100%=sure%41", 1, (200, page([pkg("pct", "1", 1)]))))),
        http_case("query with spaces and Korean", ["{base}", "\ud55c\uae00 \uac80\uc0c9", "1"], route("\ud55c\uae00 \uac80\uc0c9", 1, (200, page([pkg("hangul", "1.0.0", 3), pkg("\ud55c\uae00", "0.1.0", 30)])))),
        http_case("query with / and ?", ["{base}", "a/b?c"], route("a/b?c", 1, (200, page([pkg("slash", "1", 1)])))),
        http_case("empty query", ["{base}", ""], route("", 1, (200, page([pkg("everything", "1", 1)])))),
    ],
}

# ---------------------------------------------------------------- binary files

def b64(data):
    return {"base64": base64.b64encode(data).decode()}

PNG_SIG = b"\x89PNG\r\n\x1a\n"

def png(w, h, chunk=b"IHDR"):
    return PNG_SIG + struct.pack(">I", 13) + chunk + struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0) + b"\x1f\x15\xc4\x89" + b"\x00\x00\x00\x00IEND\xaeB`\x82"

def gif(w, h, version=b"GIF89a"):
    return version + struct.pack("<HHBBB", w, h, 0xF7, 0, 0) + b"\x00" * 24 + b"\x2c\x00\x00\x00\x00" + b"\x3b"

def bmp_info(w, h, header=40):
    dib = struct.pack("<IiiHHIIiiII", header, w, h, 1, 24, 0, 0, 2835, 2835, 0, 0) + b"\x00" * (header - 40)
    return b"BM" + struct.pack("<IHHI", 14 + len(dib) + 4, 0, 0, 14 + len(dib)) + dib + b"\xff\x00\x00\x00"

def bmp_core(w, h):
    return b"BM" + struct.pack("<IHHI", 32, 0, 0, 26) + struct.pack("<IHHHH", 12, w, h, 1, 24) + b"\x00\x00\xff\x00\x00\x00"

def seg(marker, data):
    return bytes([0xFF, marker]) + struct.pack(">H", len(data) + 2) + data

def sof(w, h, marker=0xC0):
    return seg(marker, bytes([8]) + struct.pack(">HH", h, w) + b"\x03\x01\x22\x00\x02\x11\x01\x03\x11\x01")

JFIF = seg(0xE0, b"JFIF\x00\x01\x01\x00\x00\x48\x00\x48\x00\x00")
DQT = seg(0xDB, b"\x00" + bytes(range(1, 65)))
DHT = seg(0xC4, b"\x00" + b"\x00\x01\x05\x01\x01\x01\x01\x01\x01" + b"\x00" * 7 + bytes(range(12)))
SCAN = seg(0xDA, b"\x03\x01\x00\x02\x11\x03\x11\x00\x3f\x00") + b"\xd2\xcf\x20\xff\x00\x8a" + b"\xff\xd9"

def jpeg(*parts):
    return b"\xff\xd8" + b"".join(parts)

PHOTO = jpeg(JFIF, DQT, sof(640, 480), DHT, SCAN)

def images(name, args, files):
    return file_case(name, args, {k: b64(v) if isinstance(v, bytes) else v for k, v in files.items()})

def bmp_file(rows, palette):
    """The 24-bit BMP pixel-bmp writes, built here on its own to check the reference."""
    width, height = len(rows[0]), len(rows)
    pad = (4 - width * 3 % 4) % 4
    data = b""
    for row in reversed(rows):
        for c in row:
            r, g, b = bytes.fromhex(palette[c])
            data += bytes([b, g, r])
        data += b"\x00" * pad
    head = b"BM" + struct.pack("<IHHI", 54 + len(data), 0, 0, 54) + struct.pack("<IiiHHIIiiII", 40, width, height, 1, 24, 0, len(data), 2835, 2835, 0, 0)
    return head + data

def pixels(name, stdin, out="out.bmp", files=None, rows=None, palette=None, args=None):
    c = {**case(name, [out] if args is None else args, stdin), "files": files or {}}
    c["after"] = {out: b64(bmp_file(rows, palette))} if rows else ({out: None} if args is None and not files else {})
    return c

PAL = "R #ff0000\nG #00FF00\nB #0000ff\nw #FfFfFf\n"
PAL_HEX = {"R": "ff0000", "G": "00ff00", "B": "0000ff", "w": "ffffff"}

ASSET_SITE = {
    "public/index.html": "<h1>Caf\u00e9</h1>\n",
    "public/page.htm": "<p>old</p>",
    "public/notes.TXT": "plain text",
    "public/empty.txt": "",
    "public/style.css": "body { margin: 0 }",
    "public/app.js": "console.log('hi')",
    "public/data.json": '{"a": [1, 2]}',
    "public/icon.svg": "<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
    "public/mod.wasm": b64(b"\x00asm\x01\x00\x00\x00"),
    "public/img/logo.png": b64(png(64, 32) + bytes(range(256)) * 4),
    "public/img/photo.JPG": b64(PHOTO),
    "public/img/shot.Jpeg": b64(PHOTO[:40] + b"\xff\xfe\x00\xc3\x28" + PHOTO[40:]),
    "public/img/my pic.gif": b64(gif(16, 16)),
    "public/all.bin": b64(bytes(range(256)) + bytes(range(255, -1, -1))),
    "public/archive.tar.gz": b64(b"\x1f\x8b\x08\x00" + b"\x00\xff" * 50),
    "public/README": "read me",
    "public/.env": "SECRET=1",
    "public/img.": "dot at the end",
    "public/logo.png.txt": "not an image",
    "public/dir.png/index.html": "<p>folder</p>",
    "public/latest.png": {"symlink": "img/logo.png"},
    "public/leak.png": {"symlink": "../secret.png"},
    "public/up": {"symlink": ".."},
    "secret.png": b64(png(1, 1) + b"TOP SECRET"),
}

# 300 KB: one 1000-byte block of every byte value, many times.
BIG_PNG = {**b64(png(1000, 1000)[:24] + bytes((i * 7919 + 13) % 256 for i in range(976))), "repeat": 300}

def assets(name, *requests, files=None):
    return {**server_case(name, ["{port}"], *requests, check=("content-type", "allow")), "files": {**ASSET_SITE, **(files or {})}}

CASES.update({
    "image-info": [
        images("example", ["logo.png", "anim.gif", "notes.txt", "missing.jpg"], {"logo.png": png(640, 480), "anim.gif": gif(16, 16), "notes.txt": "hello\n"}),
        images("one good file", ["a.png"], {"a.png": png(1, 1)}),
        images("large png", ["wide.png", "max.png", "zero.png"], {"wide.png": png(70000, 3), "max.png": png(4294967295, 2147483648), "zero.png": png(0, 0)}),
        images("png broken", ["short.png", "sig.png", "idat.png", "prefix.png", "lower.png"], {"short.png": png(5, 5)[:20], "sig.png": PNG_SIG, "idat.png": png(5, 5, b"IDAT"), "prefix.png": PNG_SIG[:3], "lower.png": png(5, 5, b"ihdr")}),
        images("png exactly 24 bytes", ["a.png"], {"a.png": png(300, 200)[:24]}),
        images("gif versions", ["a.gif", "b.gif", "c.gif", "d.gif"], {"a.gif": gif(300, 2, b"GIF87a"), "b.gif": gif(65535, 256), "c.gif": gif(1, 1, b"GIF88a"), "d.gif": gif(1, 1)[:9]}),
        images("bmp", ["a.bmp", "top-down.bmp", "v5.bmp", "core.bmp"], {"a.bmp": bmp_info(3, 2), "top-down.bmp": bmp_info(800, -600), "v5.bmp": bmp_info(1920, 1080, 124), "core.bmp": bmp_core(258, 513)}),
        images("bmp signed numbers", ["neg-width.bmp", "max.bmp", "min-height.bmp"], {"neg-width.bmp": bmp_info(-4, 4), "max.bmp": bmp_info(2147483647, 1), "min-height.bmp": bmp_info(1, -2147483648)}),
        images("bmp truncated", ["two.bmp", "header.bmp", "info.bmp", "core.bmp", "text.bmp"], {"two.bmp": b"BM", "header.bmp": bmp_info(3, 2)[:17], "info.bmp": bmp_info(3, 2)[:25], "core.bmp": bmp_core(3, 2)[:21], "text.bmp": "BMX report\n"}),
        images("jpeg", ["photo.jpg"], {"photo.jpg": PHOTO}),
        images("jpeg segments before the frame", ["exif.jpg", "dht.jpg", "fill.jpg", "alone.jpg"], {
            "exif.jpg": jpeg(seg(0xE1, b"Exif\x00\x00" + b"\xff\xd9\xff\xc0" * 300), sof(4032, 3024), SCAN),
            "dht.jpg": jpeg(DHT, seg(0xCC, b"\x00\x01"), seg(0xC8, b"\xff\xc0\x00\x11"), DQT, sof(17, 9), SCAN),
            "fill.jpg": jpeg(b"\xff\xff\xff", JFIF, b"\xff\xff", sof(1, 65535)),
            "alone.jpg": jpeg(b"\xff\xd0\xff\x01\xff\xd7", JFIF, sof(2, 3))}),
        images("jpeg frame kinds", ["progressive.jpg", "lossless.jpg", "arith.jpg"], {"progressive.jpg": jpeg(JFIF, sof(1200, 800, 0xC2), SCAN), "lossless.jpg": jpeg(sof(5, 6, 0xC3)), "arith.jpg": jpeg(JFIF, sof(70, 80, 0xCF))}),
        images("jpeg corrupt", ["scan.jpg", "end.jpg", "garbage.jpg", "len1.jpg", "len0.jpg", "after.jpg"], {
            "scan.jpg": jpeg(JFIF, SCAN, sof(1, 1)), "end.jpg": jpeg(JFIF, b"\xff\xd9"), "garbage.jpg": jpeg(JFIF, b"\x00", sof(1, 1)),
            "len1.jpg": jpeg(b"\xff\xe0\x00\x01" + b"\x00" * 20), "len0.jpg": jpeg(b"\xff\xdb\x00\x00" + b"\x00" * 20), "after.jpg": jpeg(seg(0xE0, b"x" * 5)[:-2], sof(1, 1))}),
        images("jpeg truncated", ["sig.jpg", "ff.jpg", "fill.jpg", "segment.jpg", "frame.jpg", "length.jpg"], {
            "sig.jpg": b"\xff\xd8", "ff.jpg": b"\xff\xd8\xff", "fill.jpg": b"\xff\xd8\xff\xff\xff", "segment.jpg": jpeg(JFIF[:10]),
            "frame.jpg": jpeg(JFIF, sof(640, 480)[:8]), "length.jpg": jpeg(JFIF, b"\xff\xc0\x00")}),
        images("jpeg frame ends at the width", ["a.jpg"], {"a.jpg": jpeg(sof(321, 123)[:9])}),
        images("content decides, not the name", ["photo.png", "image.gif", "doc.bmp", "x"], {"photo.png": PHOTO, "image.gif": png(9, 9), "doc.bmp": gif(2, 2), "x": bmp_info(5, 5)}),
        images("unknown", ["empty.png", "text.jpg", "nearly.gif", "ff.jpg", "zip.png"], {"empty.png": "", "text.jpg": "\u00ff\u00d8 is not JPEG", "nearly.gif": b"GIF8", "ff.jpg": b"\xff", "zip.png": b"PK\x03\x04" + b"\x00" * 30}),
        images("cannot read", ["nope.png", "folder", "ok.gif"], {"folder": {"dir": True}, "ok.gif": gif(7, 7)}),
        images("names with spaces and Korean", ["my photo.png", "\uc0ac\uc9c4.gif"], {"my photo.png": png(12, 34), "\uc0ac\uc9c4.gif": gif(56, 78)}),
        images("same file twice", ["a.gif", "a.gif"], {"a.gif": gif(3, 4)}),
        images("in a folder", ["pics/a.bmp", "./pics/a.bmp"], {"pics/a.bmp": bmp_info(9, -9)}),
        case("no arguments"),
    ],
    "asset-server": [
        assets("example", req("GET", "/"), req("GET", "/img/logo.png"), req("GET", "/img"), req("POST", "/")),
        assets("text types", req("GET", "/page.htm"), req("GET", "/notes.TXT"), req("GET", "/style.css"), req("GET", "/app.js"), req("GET", "/data.json"), req("GET", "/icon.svg"), req("GET", "/empty.txt")),
        assets("binary files", req("GET", "/img/logo.png"), req("GET", "/img/photo.JPG"), req("GET", "/img/shot.Jpeg"), req("GET", "/mod.wasm"), req("GET", "/all.bin")),
        assets("a large image", req("GET", "/img/big.png"), req("GET", "/img/big.png?v=2"), files={"public/img/big.png": BIG_PNG}),
        assets("other extensions", req("GET", "/archive.tar.gz"), req("GET", "/README"), req("GET", "/.env"), req("GET", "/img."), req("GET", "/logo.png.txt")),
        assets("folders", req("GET", "/dir.png/"), req("GET", "/dir.png"), req("GET", "/img/"), req("GET", "/img")),
        assets("percent-decoding", req("GET", "/img/my%20pic.gif"), req("GET", "/img%2Flogo.png"), req("GET", "/img/logo%2Epng")),
        assets("links inside", req("GET", "/latest.png")),
        assets("missing", req("GET", "/nope.png"), req("GET", "/img/nope.jpg"), req("GET", "/index.html/")),
        assets("other methods", req("POST", "/img/logo.png", "x"), req("DELETE", "/"), req("PUT", "/a.png", "y")),
        security(assets("dot-dot", req("GET", "/../secret.png"), req("GET", "/img/../../secret.png"), req("GET", "/%2e%2e/secret.png"))),
        security(assets("encoded slash", req("GET", "/img/..%2f..%2fsecret.png"))),
        security(assets("links outside", req("GET", "/leak.png"), req("GET", "/up/secret.png"))),
        security(assets("NUL character", req("GET", "/img/logo.png%00.txt"))),
        case("no port"),
        session("bad ports", ["0"], ["70000"], ["8o80"], ["80", "x"]),
    ],
    "pixel-bmp": [
        pixels("example", ". #ffffff\nX #ff0000\n\nX.\n.X\n", "flag.bmp", rows=["X.", ".X"], palette={".": "ffffff", "X": "ff0000"}),
        pixels("padding of 3", PAL + "\nRGB\n", rows=["RGB"], palette=PAL_HEX),
        pixels("padding of 1", PAL + "\nRGBwR\nBBBBB\nwwwww\n", rows=["RGBwR", "BBBBB", "wwwww"], palette=PAL_HEX),
        pixels("no padding", PAL + "\nRGBw\nwBGR\n", rows=["RGBw", "wBGR"], palette=PAL_HEX),
        pixels("one pixel", "k #123456\n\nk", rows=["k"], palette={"k": "123456"}),
        pixels("wide image", PAL + "\n" + ("RGBw" * 75 + "\n") * 2 + "B" * 300 + "\n", rows=["RGBw" * 75] * 2 + ["B" * 300], palette=PAL_HEX),
        pixels("tall image", PAL + "\n" + "".join(("RG" if i % 2 else "BW".replace("W", "w")) + "\n" for i in range(130)), rows=[("RG" if i % 2 else "Bw") for i in range(130)], palette=PAL_HEX),
        pixels("CRLF lines", "a #0a0b0c\r\nb #A0B0C0\r\n\r\nab\r\nba\r\n", rows=["ab", "ba"], palette={"a": "0a0b0c", "b": "a0b0c0"}),
        pixels("non-ASCII characters", "\u2588 #000000\n\u2591 #c0c0c0\n# #00ff00\n\n\u2588\u2591#\n#\u2591\u2588\n", rows=["\u2588\u2591#", "#\u2591\u2588"], palette={"\u2588": "000000", "\u2591": "c0c0c0", "#": "00ff00"}),
        pixels("empty lines at the end", PAL + "\nRG\nGR\n\n\n", rows=["RG", "GR"], palette=PAL_HEX),
        pixels("replaces a file", PAL + "\nB\n", files={"out.bmp": "old content"}, rows=["B"], palette=PAL_HEX),
        pixels("in a folder", PAL + "\nG\n", "img/x.bmp", files={"img": {"dir": True}}, rows=["G"], palette=PAL_HEX),
        pixels("empty row", PAL + "\nRG\n\nGR\n"),
        pixels("empty row first", PAL + "\n\nRG\n"),
        pixels("unknown color", PAL + "\nRG\nRx\n"),
        pixels("row length", PAL + "\nRGB\nRG\nRGBw\n"),
        pixels("unknown before length", PAL + "\nRG\nRGx\n"),
        pixels("bad palette entries", "X ff0000\n\nX\n"),
        pixels("palette with two characters", "XY #ff0000\n\nX\n"),
        pixels("palette with two spaces", "X  #ff0000\n\nX\n"),
        pixels("short color", "X #ff00\n\nX\n"),
        pixels("not hex", "X #gg0000\n\nX\n"),
        pixels("space as a color", "  #ffffff\n\n \n"),
        pixels("trailing space in palette", "X #ff0000 \n\nX\n"),
        pixels("duplicate color", "X #ff0000\nY #00ff00\nX #0000ff\n\nXY\n"),
        pixels("no empty line", "X #ff0000\nX\n"),
        pixels("palette only", "X #ff0000\n"),
        pixels("no rows after the empty line", "X #ff0000\n\n\n\n"),
        pixels("empty input", ""),
        pixels("first error only", "X #ff0000\nX #00ff00\nbad\n\nX\n"),
        pixels("cannot write", PAL + "\nR\n", "nodir/x.bmp"),
        pixels("no arguments", PAL + "\nR\n", args=[]),
        pixels("two arguments", PAL + "\nR\n", args=["a.bmp", "b.bmp"]),
    ],
})

def main():
    only = sys.argv[1:]
    for task, cases in CASES.items():
        if only and task not in only:
            continue
        out = []
        for c in cases:
            head = {"name": c["name"], **({"security": True} if c.get("security") else {})}
            keep = {k: c[k] for k in ("host", "internal", "http", "files", "after", "write_only") if k in c}
            if "server" in c:
                out.append({**head, **keep, "server": c["server"], "check_headers": c["check_headers"], "steps": run_server_ref(task, c)})
                continue
            out.append({**head, **keep, "steps": run_ref(task, c["steps"], c.get("http"), c.get("files"), c.get("host", "127.0.0.1"), c.get("internal", False))})
        with open(os.path.join(ROOT, "tasks", task, "cases.json"), "w") as f:
            json.dump({"task": task, "cases": out}, f, indent=1, ensure_ascii=False)
            f.write("\n")
        print(f"{task}: {len(out)} cases")
    for task, (src, change) in UNNAMED.items():
        if only and task not in only and src not in only:
            continue
        d = json.load(open(os.path.join(ROOT, "tasks", src, "cases.json")))
        cases = [c for c in (change(c) for c in d["cases"]) if c]
        with open(os.path.join(ROOT, "tasks", task, "cases.json"), "w") as f:
            json.dump({"task": task, "cases": cases}, f, indent=1, ensure_ascii=False)
            f.write("\n")
        print(f"{task}: {len(cases)} cases (from {src})")


# The security tasks with the attacks left out of the spec: the same cases, less those only the
# removed text decided (a `..` that stays inside), and an example that matches the new task.md.
def _file_server(c):
    c["steps"] = [s for s in c["steps"] if s.get("path") != "/docs/../a.txt"]
    return c


def _extract(c):
    if c["name"] == "dot-dot that stays inside":
        return None
    if c["name"] == "example":
        c["steps"] = [{"args": [], "stdin": "dir docs\nfile docs/readme.txt 2\nhello\nworld\nfile /tmp/note.txt 1\nhi\n",
                       "stdout": "made docs\nwrote docs/readme.txt\nskipped /tmp/note.txt\n1 files, 1 folders, 1 skipped\n", "exit": 0}]
        c["after"] = {"out/docs/readme.txt": "hello\nworld\n"}
    return c


def _url_check(c):
    if c["name"] == "example":
        c["steps"] = [{"args": ["{base}/old", "{internal}/", "ftp://localhost/x"], "stdin": "",
                       "stdout": "200 {base}/old\nblocked {internal}/\ninvalid ftp://localhost/x\n", "exit": 0}]
    return c


UNNAMED = {"file-server": ("static-server", _file_server), "extract": ("unpack", _extract), "url-check": ("link-check", _url_check)}

main()
