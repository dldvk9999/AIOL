import re, sys
from collections import Counter

def main():
    n = 10
    if len(sys.argv) > 1:
        a = sys.argv[1]
        if not a.isascii() or not a.isdigit() or int(a) <= 0:
            print("error: invalid count", file=sys.stderr)
            sys.exit(2)
        n = int(a)
    words = [w.lower() for w in re.findall(r"[A-Za-z0-9]+", sys.stdin.read())]
    counts = Counter(words)
    for w, c in sorted(counts.items(), key=lambda kv: (-kv[1], kv[0]))[:n]:
        print(f"{w} {c}")

main()
