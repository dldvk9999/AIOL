import re, sys

def main():
    lines = sys.stdin.read().split("\n")
    totals = {}
    for i, raw in enumerate(lines):
        line = raw.rstrip("\r")
        if i == 0 or line.strip() == "":
            continue
        parts = [p.strip() for p in line.split(",")]
        ok = len(parts) == 3 and parts[0] != "" and re.fullmatch(r"[0-9]+", parts[1]) and re.fullmatch(r"[0-9]+(\.[0-9]+)?", parts[2])
        if not ok:
            print(f"line {i + 1}: invalid", file=sys.stderr)
            sys.exit(1)
        item, qty, price = parts[0], int(parts[1]), float(parts[2])
        q, amt = totals.get(item, (0, 0.0))
        totals[item] = (q + qty, amt + qty * price)
    grand = 0.0
    for item in sorted(totals, key=lambda s: s.encode()):
        q, amt = totals[item]
        grand += amt
        print(f"{item} {q} {amt:.2f}")
    print(f"TOTAL {grand:.2f}")

main()
