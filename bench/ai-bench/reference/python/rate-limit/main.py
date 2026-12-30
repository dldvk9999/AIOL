import sys
from collections import deque


def num(s, lo, hi):
    return 1 <= len(s) and all("0" <= c <= "9" for c in s) and lo <= int(s) <= hi


OK = set("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789._-")


def main():
    a = sys.argv[1:]
    if len(a) != 2 or not num(a[0], 1, 1000000) or not num(a[1], 1, 1000000):
        print("error: usage: main <limit> <window>")
        sys.exit(2)
    limit, window = int(a[0]), int(a[1])
    lines = sys.stdin.buffer.read().decode("utf-8").split("\n")
    if lines and lines[-1] == "":
        lines.pop()
    seen = {}
    counts = {}
    last = None
    out = []
    for n, raw in enumerate(lines, 1):
        words = [w for w in raw.replace("\t", " ").replace("\r", " ").split(" ") if w]
        if not words:
            continue
        if len(words) != 2 or not num(words[0], 0, 1000000000) or not (1 <= len(words[1]) <= 32 and all(c in OK for c in words[1])):
            out.append(f"error: line {n}: bad request")
            sys.stdout.write("".join(l + "\n" for l in out))
            sys.exit(1)
        t, who = int(words[0]), words[1]
        if last is not None and t < last:
            out.append(f"error: line {n}: time goes backwards")
            sys.stdout.write("".join(l + "\n" for l in out))
            sys.exit(1)
        last = t
        q = seen.setdefault(who, deque())
        c = counts.setdefault(who, [0, 0])
        while q and q[0] <= t - window:
            q.popleft()
        if len(q) < limit:
            q.append(t)
            c[0] += 1
            out.append(f"{t} {who} allow")
        else:
            c[1] += 1
            out.append(f"{t} {who} deny {q[0] + window - t}")
    out.append("--")
    for who in sorted(counts, key=lambda s: s.encode()):
        out.append(f"{who} allowed={counts[who][0]} denied={counts[who][1]}")
    sys.stdout.write("".join(l + "\n" for l in out))


main()
