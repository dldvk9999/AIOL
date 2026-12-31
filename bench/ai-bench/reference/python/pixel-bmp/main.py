import re
import struct
import sys


def fail(n, msg):
    print(f"error: line {n}: {msg}")
    sys.exit(1)


def main():
    args = sys.argv[1:]
    if len(args) != 1:
        print("error: usage: main <out>")
        sys.exit(2)
    out = args[0]
    text = sys.stdin.buffer.read().decode("utf-8", "replace")
    lines = text.split("\n")
    if lines and lines[-1] == "":
        lines.pop()
    lines = [l[:-1] if l.endswith("\r") else l for l in lines]
    palette = {}
    i = 0
    while i < len(lines) and lines[i] != "":
        m = re.fullmatch(r"([^ ]) #([0-9a-fA-F]{6})", lines[i])
        if not m:
            fail(i + 1, "bad palette entry")
        if m.group(1) in palette:
            fail(i + 1, "duplicate color")
        palette[m.group(1)] = bytes.fromhex(m.group(2))
        i += 1
    rows = lines[i + 1:] if i < len(lines) else []
    first = i + 2
    while rows and rows[-1] == "":
        rows.pop()
    if not rows:
        print("error: no rows")
        sys.exit(1)
    width = len(rows[0])
    for k, row in enumerate(rows):
        n = first + k
        if row == "":
            fail(n, "empty row")
        for c in row:
            if c not in palette:
                fail(n, f"unknown color '{c}'")
        if len(row) != width:
            fail(n, f"row has {len(row)} pixels, expected {width}")
    height = len(rows)
    pad = (4 - width * 3 % 4) % 4
    data = b"".join(b"".join(palette[c][::-1] for c in row) + b"\0" * pad for row in reversed(rows))
    size = 54 + len(data)
    head = b"BM" + struct.pack("<IIIIiiHHIIiiII", size, 0, 54, 40, width, height, 1, 24, 0, len(data), 2835, 2835, 0, 0)
    try:
        with open(out, "wb") as f:
            f.write(head + data)
    except OSError:
        print(f"error: cannot write {out}")
        sys.exit(1)
    print(f"wrote {out}: {width}x{height}, {size} bytes")


main()
