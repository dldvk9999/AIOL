import sys


class Bad(Exception):
    pass


def parse(path, text):
    """Records as (start line, fields)."""
    recs = []
    i, n, line = 0, len(text), 1
    while i < n:
        if text[i] == "\n":
            i += 1
            line += 1
            continue
        if text.startswith("\r\n", i):
            i += 2
            line += 1
            continue
        start = line
        fields = []
        while True:
            if i < n and text[i] == '"':
                i += 1
                buf = []
                while True:
                    if i >= n:
                        raise Bad(f"error: {path} line {start}: unterminated quote")
                    c = text[i]
                    if c == '"':
                        if i + 1 < n and text[i + 1] == '"':
                            buf.append('"')
                            i += 2
                            continue
                        i += 1
                        break
                    if c == "\n":
                        line += 1
                    buf.append(c)
                    i += 1
                fields.append("".join(buf))
                if i < n and text[i] == ",":
                    i += 1
                    continue
                if i >= n or text[i] == "\n" or text.startswith("\r\n", i):
                    break
                raise Bad(f"error: {path} line {start}: bad quote")
            buf = []
            while i < n and text[i] not in ",\n" and not text.startswith("\r\n", i):
                if text[i] == '"':
                    raise Bad(f"error: {path} line {start}: bad quote")
                buf.append(text[i])
                i += 1
            fields.append("".join(buf))
            if i < n and text[i] == ",":
                i += 1
                continue
            break
        recs.append((start, fields))
        if i < n and text[i] == "\n":
            i += 1
            line += 1
        elif text.startswith("\r\n", i):
            i += 2
            line += 1
    return recs


def load(path, key):
    try:
        with open(path, "rb") as f:
            text = f.read().decode("utf-8")
    except (OSError, UnicodeDecodeError):
        raise Bad(f"error: cannot read {path}")
    recs = parse(path, text)
    if not recs:
        raise Bad(f"error: {path}: no header")
    header = recs[0][1]
    seen = set()
    for h in header:
        if h in seen:
            raise Bad(f"error: {path}: duplicate column {h}")
        seen.add(h)
    for start, fs in recs[1:]:
        if len(fs) != len(header):
            raise Bad(f"error: {path} line {start}: expected {len(header)} fields, got {len(fs)}")
    if key not in header:
        raise Bad(f"error: {path}: no column {key}")
    return header, [fs for _, fs in recs[1:]]


def esc(f):
    if any(c in f for c in ',"\r\n'):
        return '"' + f.replace('"', '""') + '"'
    return f


def main():
    a = sys.argv[1:]
    keep = False
    if a and a[0] == "--left":
        keep, a = True, a[1:]
    if len(a) != 3:
        print("error: usage: main [--left] <left.csv> <right.csv> <key>")
        sys.exit(2)
    lp, rp, key = a
    try:
        lh, lrows = load(lp, key)
        rh, rrows = load(rp, key)
    except Bad as e:
        print(e)
        sys.exit(1)
    li, ri = lh.index(key), rh.index(key)
    header = [key] + [h for j, h in enumerate(lh) if j != li]
    for j, h in enumerate(rh):
        if j != ri:
            header.append(h + "_right" if h in header else h)
    out = [",".join(esc(h) for h in header)]
    by = {}
    for r in rrows:
        by.setdefault(r[ri], []).append([f for j, f in enumerate(r) if j != ri])
    for l in lrows:
        left = [l[li]] + [f for j, f in enumerate(l) if j != li]
        ms = by.get(l[li], [])
        for m in ms:
            out.append(",".join(esc(f) for f in left + m))
        if not ms and keep:
            out.append(",".join(esc(f) for f in left + [""] * (len(rh) - 1)))
    sys.stdout.write("".join(r + "\n" for r in out))


main()
