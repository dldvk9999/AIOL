import re, sys

TIME = re.compile(r"([0-9]{2}):([0-9]{2})-([0-9]{2}):([0-9]{2})")

def minutes(h, m, end):
    h, m = int(h), int(m)
    if m > 59 or h > 24 or (h == 24 and (m != 0 or not end)):
        return None
    return h * 60 + m

def fmt(t):
    return f"{t // 60:02d}:{t % 60:02d}"

def main():
    args = sys.argv[1:]
    gaps = False
    if args == ["--gaps"]:
        gaps = True
    elif args:
        print("error: unknown option", file=sys.stderr)
        sys.exit(2)
    ranges = []
    for n, raw in enumerate(sys.stdin.read().split("\n"), 1):
        line = raw.strip()
        if line == "":
            continue
        m = TIME.fullmatch(line)
        s = m and minutes(m[1], m[2], False)
        e = m and minutes(m[3], m[4], True)
        if not m or s is None or e is None or s >= e:
            print(f"line {n}: invalid", file=sys.stderr)
            sys.exit(1)
        ranges.append((s, e))
    merged = []
    for s, e in sorted(ranges):
        if merged and s <= merged[-1][1]:
            merged[-1][1] = max(merged[-1][1], e)
        else:
            merged.append([s, e])
    shown = [(merged[i][1], merged[i + 1][0]) for i in range(len(merged) - 1)] if gaps else merged
    out = [f"{fmt(s)}-{fmt(e)}" for s, e in shown]
    total = sum(e - s for s, e in shown)
    out.append(f"total {total // 60}h{total % 60:02d}m")
    print("\n".join(out))

main()
