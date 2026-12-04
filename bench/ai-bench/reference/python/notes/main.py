import os, re, sys

NAME = re.compile(r"[a-z0-9_-]{1,32}")

def fail(msg, code):
    print(msg, file=sys.stderr)
    sys.exit(code)

def main():
    args = sys.argv[1:]
    if len(args) >= 3 and args[0] == "put" and NAME.fullmatch(args[1]):
        with open(args[1] + ".note", "w", encoding="utf-8", newline="") as f:
            f.write(" ".join(args[2:]))
        print(f"saved {args[1]}")
    elif len(args) == 2 and args[0] == "get" and NAME.fullmatch(args[1]):
        path = args[1] + ".note"
        if not os.path.exists(path):
            fail(f"error: no note {args[1]}", 1)
        with open(path, encoding="utf-8", newline="") as f:
            print(f.read())
    else:
        fail("error: invalid arguments", 2)

main()
