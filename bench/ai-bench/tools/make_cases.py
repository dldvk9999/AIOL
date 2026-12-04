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
}

def main():
    only = sys.argv[1:]
    for task, cases in CASES.items():
        if only and task not in only:
            continue
        out = [{"name": c["name"], "steps": run_ref(task, c["steps"])} for c in cases]
        with open(os.path.join(ROOT, "tasks", task, "cases.json"), "w") as f:
            json.dump({"task": task, "cases": out}, f, indent=1, ensure_ascii=False)
            f.write("\n")
        print(f"{task}: {len(out)} cases")

main()
