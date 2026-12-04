import sys

def main():
    words = {w.lower() for w in sys.stdin.read().split()}
    groups = {}
    for w in words:
        groups.setdefault("".join(sorted(w)), []).append(w)
    lines = [sorted(g) for g in groups.values() if len(g) >= 2]
    for g in sorted(lines, key=lambda g: g[0]):
        print(" ".join(g))

main()
