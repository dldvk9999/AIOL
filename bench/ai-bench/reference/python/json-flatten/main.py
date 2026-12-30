import json
import sys

SPECIAL = set('\\.[]=')


def jstr(s):
    out = ['"']
    for c in s:
        if c == '"':
            out.append('\\"')
        elif c == "\\":
            out.append("\\\\")
        elif c == "\n":
            out.append("\\n")
        elif c == "\r":
            out.append("\\r")
        elif c == "\t":
            out.append("\\t")
        elif c == "\b":
            out.append("\\b")
        elif c == "\f":
            out.append("\\f")
        elif ord(c) < 0x20:
            out.append("\\u%04x" % ord(c))
        else:
            out.append(c)
    out.append('"')
    return "".join(out)


def jval(v):
    if v is True:
        return "true"
    if v is False:
        return "false"
    if v is None:
        return "null"
    if isinstance(v, int):
        return str(v)
    if isinstance(v, str):
        return jstr(v)
    if isinstance(v, list):
        return "[" + ",".join(jval(x) for x in v) + "]"
    return "{" + ",".join(jstr(k) + ":" + jval(x) for k, x in v.items()) + "}"


def key_text(k):
    return "".join("\\" + c if c in SPECIAL else c for c in k)


def flatten(text):
    try:
        doc = json.loads(text)
    except ValueError:
        return None
    if not isinstance(doc, (dict, list)):
        return None
    out = []
    # The top level: keys get no leading dot.
    if isinstance(doc, dict):
        for k, x in doc.items():
            walk2(x, key_text(k), out)
    else:
        for i, x in enumerate(doc):
            walk2(x, f"[{i}]", out)
    return out


def walk2(v, path, out):
    if isinstance(v, dict) and v:
        for k, x in v.items():
            walk2(x, path + "." + key_text(k), out)
    elif isinstance(v, list) and v:
        for i, x in enumerate(v):
            walk2(x, path + f"[{i}]", out)
    else:
        out.append(f"{path}={jval(v)}")


def split_line(line):
    """(path, value) at the first unescaped `=`, or None."""
    i = 0
    while i < len(line):
        c = line[i]
        if c == "\\":
            i += 2
            continue
        if c == "=":
            return line[:i], line[i + 1:]
        i += 1
    return None


def parse_path(p):
    """A list of str (keys) and int (indexes), or None."""
    segs = []
    i, n = 0, len(p)

    def key(i):
        buf = []
        while i < n and p[i] not in ".[":
            c = p[i]
            if c == "\\":
                if i + 1 >= n or p[i + 1] not in SPECIAL:
                    return None, i
                buf.append(p[i + 1])
                i += 2
                continue
            if c in "]=":
                return None, i
            buf.append(c)
            i += 1
        return "".join(buf), i

    if n == 0 or p[0] != "[":
        k, i = key(0)
        if k is None:
            return None
        segs.append(k)
    while i < n:
        if p[i] == "[":
            j = p.find("]", i)
            if j < 0:
                return None
            d = p[i + 1:j]
            if not d or not all("0" <= c <= "9" for c in d) or (len(d) > 1 and d[0] == "0"):
                return None
            segs.append(int(d))
            i = j + 1
        elif p[i] == ".":
            k, i = key(i + 1)
            if k is None:
                return None
            segs.append(k)
        else:
            return None
    return segs


def parse_value(v):
    if v == "{}":
        return {}
    if v == "[]":
        return []
    if v in ("true", "false", "null"):
        return {"true": True, "false": False, "null": None}[v]
    if v[:1] == '"':
        try:
            s = json.loads(v)
        except ValueError:
            raise ValueError
        if not isinstance(s, str) or v[-1:] != '"' or len(v) < 2:
            raise ValueError
        return s
    neg = v[:1] == "-"
    d = v[1:] if neg else v
    if not d or not all("0" <= c <= "9" for c in d) or (len(d) > 1 and d[0] == "0"):
        raise ValueError
    x = -int(d) if neg else int(d)
    if abs(x) > 1000000000:
        raise ValueError
    return x


def unflatten(lines):
    root = None
    filled = set()  # ids of containers that came from `{}`/`[]` values (leaves)
    for n, raw in enumerate(lines, 1):
        line = raw[:-1] if raw.endswith("\r") else raw
        if line == "":
            continue
        sp = split_line(line)
        if sp is None:
            return f"error: line {n}: bad path"
        segs = parse_path(sp[0])
        if segs is None:
            return f"error: line {n}: bad path"
        try:
            value = parse_value(sp[1])
        except ValueError:
            return f"error: line {n}: bad value"
        want_root = dict if isinstance(segs[0], str) else list
        if root is None:
            root = want_root()
        elif not isinstance(root, want_root):
            return f"error: line {n}: conflict"
        cur = root
        for i, s in enumerate(segs):
            last = i == len(segs) - 1
            nxt_kind = None if last else (dict if isinstance(segs[i + 1], str) else list)
            if isinstance(s, str):
                if s in cur:
                    if last:
                        return f"error: line {n}: conflict"
                    child = cur[s]
                    if not isinstance(child, nxt_kind) or id(child) in filled:
                        return f"error: line {n}: conflict"
                    cur = child
                else:
                    if last:
                        cur[s] = value
                        if isinstance(value, (dict, list)):
                            filled.add(id(value))
                    else:
                        cur[s] = nxt_kind()
                        cur = cur[s]
            else:
                if s < len(cur):
                    if last:
                        return f"error: line {n}: conflict"
                    child = cur[s]
                    if not isinstance(child, nxt_kind) or id(child) in filled:
                        return f"error: line {n}: conflict"
                    cur = child
                elif s == len(cur):
                    if last:
                        cur.append(value)
                        if isinstance(value, (dict, list)):
                            filled.add(id(value))
                    else:
                        cur.append(nxt_kind())
                        cur = cur[-1]
                else:
                    return f"error: line {n}: index out of order"
    return jval(root if root is not None else {})


def main():
    if sys.argv[1:] not in (["flatten"], ["unflatten"]):
        print("error: usage: main flatten|unflatten")
        sys.exit(2)
    text = sys.stdin.buffer.read().decode("utf-8")
    if sys.argv[1] == "flatten":
        out = flatten(text)
        if out is None:
            print("error: bad input")
            sys.exit(1)
        sys.stdout.write("".join(l + "\n" for l in out))
        return
    lines = text.split("\n")
    if lines and lines[-1] == "":
        lines.pop()
    r = unflatten(lines)
    print(r)
    if r.startswith("error: "):
        sys.exit(1)


main()
