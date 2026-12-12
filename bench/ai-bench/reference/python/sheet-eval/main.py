import re, sys
from decimal import Decimal, ROUND_HALF_UP, getcontext

getcontext().prec = 80
CELL = re.compile(r"[A-Z][1-9][0-9]?")
NUMBER = re.compile(r"-?[0-9]+(\.[0-9]{1,4})?")
LIMIT = Decimal(10) ** 12
Q = Decimal("0.0001")
FUNCS = ("SUM", "MIN", "MAX", "AVG")


class ParseError(Exception):
    pass


class Err:
    def __init__(self, name):
        self.name = name


def tokenize(text):
    toks, i = [], 0
    while i < len(text):
        c = text[i]
        if c == " ":
            i += 1
        elif c in "+-*/(),:":
            toks.append(c)
            i += 1
        elif c.isdigit():
            m = re.match(r"[0-9]+(\.[0-9]+)?", text[i:])
            s = m.group(0)
            if "." in s and len(s.split(".")[1]) > 4:
                raise ParseError()
            if text[i + len(s):i + len(s) + 1] == ".":
                raise ParseError()
            toks.append(("num", Decimal(s)))
            i += len(s)
        elif "A" <= c <= "Z":
            m = re.match(r"[A-Z0-9]+", text[i:])
            s = m.group(0)
            if CELL.fullmatch(s):
                toks.append(("cell", s))
            elif s in FUNCS:
                toks.append(("func", s))
            else:
                raise ParseError()
            i += len(s)
        else:
            raise ParseError()
    return toks


def parse(text):
    toks = tokenize(text)
    pos = [0]

    def peek():
        return toks[pos[0]] if pos[0] < len(toks) else None

    def take(want=None):
        t = peek()
        if t is None or (want is not None and t != want):
            raise ParseError()
        pos[0] += 1
        return t

    def expr():
        node = term()
        while peek() in ("+", "-"):
            op = take()
            node = ("bin", op, node, term())
        return node

    def term():
        node = factor()
        while peek() in ("*", "/"):
            op = take()
            node = ("bin", op, node, factor())
        return node

    def factor():
        t = take()
        if t == "-":
            return ("neg", factor())
        if t == "(":
            e = expr()
            take(")")
            return e
        if isinstance(t, tuple):
            if t[0] == "num":
                return ("num", t[1])
            if t[0] == "cell":
                return ("cell", t[1])
            if t[0] == "func":
                take("(")
                args = [arg()]
                while peek() == ",":
                    take()
                    args.append(arg())
                take(")")
                return ("func", t[1], args)
        raise ParseError()

    def arg():
        t = peek()
        nxt = toks[pos[0] + 1] if pos[0] + 1 < len(toks) else None
        if isinstance(t, tuple) and t[0] == "cell" and nxt == ":":
            take()
            take()
            t2 = take()
            if not (isinstance(t2, tuple) and t2[0] == "cell"):
                raise ParseError()
            return ("range", t[1], t2[1])
        return expr()

    node = expr()
    if peek() is not None:
        raise ParseError()
    return node


def col_row(c):
    return ord(c[0]) - ord("A"), int(c[1:])


def range_cells(a, b, defined):
    (c1, r1), (c2, r2) = col_row(a), col_row(b)
    out = []
    for r in range(min(r1, r2), max(r1, r2) + 1):
        for c in range(min(c1, c2), max(c1, c2) + 1):
            name = chr(ord("A") + c) + str(r)
            if name in defined:
                out.append(name)
    return out


def refs(node, defined):
    kind = node[0]
    if kind == "cell":
        return [node[1]] if node[1] in defined else []
    if kind == "neg":
        return refs(node[1], defined)
    if kind == "bin":
        return refs(node[2], defined) + refs(node[3], defined)
    if kind == "func":
        out = []
        for a in node[2]:
            out += range_cells(a[1], a[2], defined) if a[0] == "range" else refs(a, defined)
        return out
    return []


def check(v):
    if isinstance(v, Err):
        return v
    return Err("#NUM!") if abs(v) >= LIMIT else v


def rnd(v):
    return v.quantize(Q, rounding=ROUND_HALF_UP)


def main():
    lines = sys.stdin.read().split("\n")
    order, content = [], {}
    for n, line in enumerate(lines, 1):
        if line.strip(" ") == "":
            continue
        name, _, rest = line.partition(" ")
        rest = rest.strip(" ")
        if not CELL.fullmatch(name) or rest == "" or name in content:
            print(f"error: line {n}")
            sys.exit(2)
        order.append(name)
        content[name] = rest

    trees = {}
    for name, text in content.items():
        if text.startswith("="):
            try:
                trees[name] = parse(text[1:])
            except ParseError:
                trees[name] = None
        elif NUMBER.fullmatch(text):
            trees[name] = ("num", Decimal(text))
        else:
            trees[name] = None

    graph = {n: (refs(t, content) if t else []) for n, t in trees.items()}

    # Tarjan's strongly connected components: a cell is in a cycle when its component
    # has more than one cell or it refers to itself.
    index, low, stack, on, cyclic, counter = {}, {}, [], set(), set(), [0]
    sys.setrecursionlimit(100000)

    def strong(v):
        index[v] = low[v] = counter[0]
        counter[0] += 1
        stack.append(v)
        on.add(v)
        for w in graph[v]:
            if w not in index:
                strong(w)
                low[v] = min(low[v], low[w])
            elif w in on:
                low[v] = min(low[v], index[w])
        if low[v] == index[v]:
            comp = []
            while True:
                w = stack.pop()
                on.discard(w)
                comp.append(w)
                if w == v:
                    break
            if len(comp) > 1 or v in graph[v]:
                cyclic.update(comp)

    for v in order:
        if v not in index:
            strong(v)

    memo = {}

    def value(name):
        if name not in content:
            return Decimal(0)
        if name in memo:
            return memo[name]
        if name in cyclic:
            v = Err("#CYCLE!")
        elif trees[name] is None:
            v = Err("#PARSE!")
        else:
            v = ev(trees[name])
        memo[name] = v
        return v

    def ev(node):
        kind = node[0]
        if kind == "num":
            return check(node[1])
        if kind == "cell":
            return value(node[1])
        if kind == "neg":
            v = ev(node[1])
            return v if isinstance(v, Err) else -v
        if kind == "bin":
            a, b = ev(node[2]), ev(node[3])
            if isinstance(a, Err):
                return a
            if isinstance(b, Err):
                return b
            op = node[1]
            if op == "+":
                return check(a + b)
            if op == "-":
                return check(a - b)
            if op == "*":
                return check(rnd(a * b))
            if b == 0:
                return Err("#DIV/0!")
            return check(rnd(a / b))
        if kind == "func":
            vals = []
            for a in node[2]:
                if a[0] == "range":
                    vs = [value(c) for c in range_cells(a[1], a[2], content)]
                else:
                    vs = [ev(a)]
                for v in vs:
                    if isinstance(v, Err):
                        return v
                    vals.append(v)
            f = node[1]
            if f == "SUM":
                return check(sum(vals, Decimal(0)))
            if not vals:
                return Err("#VALUE!")
            if f == "MIN":
                return check(min(vals))
            if f == "MAX":
                return check(max(vals))
            return check(rnd(sum(vals, Decimal(0)) / len(vals)))
        raise AssertionError(node)

    for name in order:
        v = value(name)
        if isinstance(v, Err):
            print(f"{name} {v.name}")
            continue
        s = format(v, "f")
        if "." in s:
            s = s.rstrip("0").rstrip(".")
        if s in ("-0", ""):
            s = "0"
        print(f"{name} {s}")


main()
