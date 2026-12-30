import os
import sys

USAGE = "error: usage: main <dir> [--top <n>]"


def ext_of(name):
    dot = name.rfind(".")
    if dot <= 0 or dot == len(name) - 1:
        return "(none)"
    return "".join(c.lower() if "A" <= c <= "Z" else c for c in name[dot + 1:])


def main():
    args = sys.argv[1:]
    top = 3
    if len(args) == 3 and args[1] == "--top":
        t = args[2]
        if not (t.isascii() and t.isdigit() and len(t) <= 3 and 1 <= int(t) <= 100):
            print(USAGE)
            sys.exit(2)
        top = int(t)
    elif len(args) != 1:
        print(USAGE)
        sys.exit(2)
    root = args[0]
    if not os.path.lexists(root):
        print(f"error: not found: {root}")
        sys.exit(1)
    if not os.path.isdir(root):
        print(f"error: not a directory: {root}")
        sys.exit(1)
    files, dirs, links = [], 0, 0
    exts = {}
    stack = [""]
    while stack:
        rel = stack.pop()
        here = os.path.join(root, rel) if rel else root
        for name in os.listdir(here):
            path = f"{rel}/{name}" if rel else name
            full = os.path.join(root, path)
            if os.path.islink(full):
                links += 1
            elif os.path.isdir(full):
                dirs += 1
                stack.append(path)
            elif os.path.isfile(full):
                size = os.lstat(full).st_size
                files.append((size, path))
                e = ext_of(name)
                n, b = exts.get(e, (0, 0))
                exts[e] = (n + 1, b + size)
    print(f"files {len(files)}")
    print(f"dirs {dirs}")
    print(f"links {links}")
    print(f"bytes {sum(s for s, _ in files)}")
    print("largest")
    for size, path in sorted(files, key=lambda f: (-f[0], f[1].encode()))[:top]:
        print(f"  {size} {path}")
    print("extensions")
    for e, (n, b) in sorted(exts.items(), key=lambda kv: (-kv[1][1], kv[0].encode())):
        print(f"  {e} {n} {b}")


main()
