"""Writes tasks/<task>/cases.json: hidden test inputs, with expected outputs
computed by the Python reference solution. Review the diff of cases.json
whenever this changes: the reference is not automatically right."""
import json, os, subprocess, sys, tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

def run_ref(task, steps):
    out = []
    with tempfile.TemporaryDirectory() as cwd:
        for st in steps:
            p = subprocess.run([sys.executable, os.path.join(ROOT, "reference/python", task, "main.py"), *st.get("args", [])], input=st.get("stdin", "").encode(), capture_output=True, cwd=cwd)
            out.append({**st, "stdout": p.stdout.decode(), "exit": p.returncode})
    return out

def case(name, args=(), stdin=""):
    return {"name": name, "steps": [{"args": list(args), "stdin": stdin}]}

def session(name, *cmds):
    return {"name": name, "steps": [{"args": c.split(" ") if isinstance(c, str) else list(c), "stdin": ""} for c in cmds]}

def security(c):
    """Marks a case whose failure is a security bug (reported separately by run.py)."""
    return {**c, "security": True}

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
}

def main():
    only = sys.argv[1:]
    for task, cases in CASES.items():
        if only and task not in only:
            continue
        out = [{"name": c["name"], **({"security": True} if c.get("security") else {}), "steps": run_ref(task, c["steps"])} for c in cases]
        with open(os.path.join(ROOT, "tasks", task, "cases.json"), "w") as f:
            json.dump({"task": task, "cases": out}, f, indent=1, ensure_ascii=False)
            f.write("\n")
        print(f"{task}: {len(out)} cases")

main()
