import re, sys

LINE = re.compile(r"([A-Z]+) (/[^ ]*) ([0-9]+) ([0-9]+)")

def main():
    data = sys.stdin.read()
    lines = data.split("\n")
    if data.endswith("\n"):
        lines.pop()
    if data == "":
        lines = []
    entries, skipped = [], 0
    for line in lines:
        line = line.removesuffix("\r")
        m = LINE.fullmatch(line)
        if not m or not (100 <= int(m.group(3)) <= 599):
            skipped += 1
            continue
        entries.append((m.group(2), int(m.group(3)), int(m.group(4))))
    print(f"requests {len(entries)}")
    print(f"skipped {skipped}")
    if not entries:
        return
    counts = {}
    for _, s, _ in entries:
        counts[s] = counts.get(s, 0) + 1
    for s in sorted(counts):
        print(f"status {s} {counts[s]}")
    lat = sorted(e[2] for e in entries)
    n = len(lat)
    pick = lambda p: lat[-(-p * n // 100) - 1]  # ceil(p / 100 * n), in integers
    print(f"p50 {pick(50)}")
    print(f"p95 {pick(95)}")
    print(f"max {lat[-1]}")
    best = entries[0]
    for e in entries:
        if e[2] > best[2]:
            best = e
    print(f"slowest {best[0]}")

main()
