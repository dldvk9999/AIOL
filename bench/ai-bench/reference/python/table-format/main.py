import re, sys

NUM = re.compile(r"-?[0-9]+(\.[0-9]+)?")

def main():
    rows = []
    for raw in sys.stdin.read().split("\n"):
        line = raw[:-1] if raw.endswith("\r") else raw
        if line != "":
            rows.append(line.split("\t"))
    if not rows:
        return
    n = max(len(r) for r in rows)
    rows = [r + [""] * (n - len(r)) for r in rows]
    width = [max(len(r[c]) for r in rows) for c in range(n)]
    numeric = []
    for c in range(n):
        body = [r[c] for r in rows[1:] if r[c] != ""]
        numeric.append(bool(body) and all(NUM.fullmatch(x) for x in body))
    def fmt(r):
        cells = [r[c].rjust(width[c]) if numeric[c] else r[c].ljust(width[c]) for c in range(n)]
        return " | ".join(cells).rstrip(" ")
    out = [fmt(rows[0]), "-+-".join("-" * w for w in width)]
    out += [fmt(r) for r in rows[1:]]
    print("\n".join(out))

main()
