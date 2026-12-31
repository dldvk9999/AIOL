import sys

PNG = b"\x89PNG\r\n\x1a\n"


class Truncated(Exception):
    pass


class Corrupt(Exception):
    pass


def need(data, n):
    if len(data) < n:
        raise Truncated()


def be(data, at, size):
    need(data, at + size)
    return int.from_bytes(data[at:at + size], "big")


def le(data, at, size, signed=False):
    need(data, at + size)
    return int.from_bytes(data[at:at + size], "little", signed=signed)


def png(d):
    need(d, 24)
    if d[12:16] != b"IHDR":
        raise Corrupt()
    return be(d, 16, 4), be(d, 20, 4)


def gif(d):
    need(d, 10)
    return le(d, 6, 2), le(d, 8, 2)


def bmp(d):
    if le(d, 14, 4) == 12:
        need(d, 22)
        return le(d, 18, 2), le(d, 20, 2)
    need(d, 26)
    w, h = le(d, 18, 4, True), le(d, 22, 4, True)
    if w < 0:
        raise Corrupt()
    return w, abs(h)


def jpeg(d):
    i = 2
    while True:
        need(d, i + 1)
        if d[i] != 0xFF:
            raise Corrupt()
        i += 1
        need(d, i + 1)
        while d[i] == 0xFF:
            i += 1
            need(d, i + 1)
        m = d[i]
        i += 1
        if m == 0x01 or 0xD0 <= m <= 0xD7:
            continue
        if m in (0xD9, 0xDA):
            raise Corrupt()
        n = be(d, i, 2)
        if n < 2:
            raise Corrupt()
        if 0xC0 <= m <= 0xCF and m not in (0xC4, 0xC8, 0xCC):
            return be(d, i + 5, 2), be(d, i + 3, 2)
        i += n


def info(path):
    try:
        with open(path, "rb") as f:
            d = f.read()
    except OSError:
        return "cannot read", False
    for sig, name, size in ((PNG, "png", png), (b"GIF87a", "gif", gif), (b"GIF89a", "gif", gif), (b"BM", "bmp", bmp), (b"\xff\xd8", "jpeg", jpeg)):
        if d.startswith(sig):
            try:
                w, h = size(d)
            except Truncated:
                return "truncated", False
            except Corrupt:
                return "corrupt", False
            return f"{name} {w}x{h}", True
    return "unknown format", False


def main():
    paths = sys.argv[1:]
    if not paths:
        print("error: usage: main <file>...")
        sys.exit(2)
    ok = True
    for p in paths:
        text, good = info(p)
        print(f"{p}: {text}")
        ok = ok and good
    sys.exit(0 if ok else 1)


main()
