import re, sys

LO, HI = -(2 ** 63), 2 ** 63 - 1
LABEL = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")
REG = re.compile(r"r[0-7]")
# Operand kinds: r = register, v = value (register or literal), l = label.
OPS = {
    "set": "rv", "add": "rvv", "sub": "rvv", "mul": "rvv", "div": "rvv", "mod": "rvv",
    "jmp": "l", "jz": "vl", "jnz": "vl", "jlt": "vvl",
    "push": "v", "pop": "r", "call": "l", "ret": "", "print": "v", "halt": "",
}


class Bad(Exception):
    pass


def operand(kind, text):
    if kind == "r":
        if not REG.fullmatch(text):
            raise Bad()
        return ("reg", int(text[1]))
    if kind == "v":
        if REG.fullmatch(text):
            return ("reg", int(text[1]))
        if re.fullmatch(r"-?[0-9]+", text) and LO <= int(text) <= HI:
            return ("lit", int(text))
        raise Bad()
    if not LABEL.fullmatch(text) or REG.fullmatch(text):
        raise Bad()
    return ("label", text)


def main():
    lines = sys.stdin.read().split("\n")
    labels, prog, bad = {}, [], []
    uses = []  # (line, label)
    for n, raw in enumerate(lines, 1):
        text = raw.split(";", 1)[0].strip(" \t\r")
        m = re.match(r"([A-Za-z_][A-Za-z0-9_]*)[ \t]*:", text)
        if m:
            name = m.group(1)
            if REG.fullmatch(name) or name in labels:
                bad.append(n)
            else:
                labels[name] = len(prog)
            text = text[m.end():].strip(" \t")
        if not text:
            continue
        parts = re.match(r"([^ \t]+)[ \t]*(.*)", text)
        name, rest = parts.group(1), parts.group(2)
        args = [a.strip(" \t") for a in rest.split(",")] if rest else []
        try:
            if name not in OPS or len(args) != len(OPS[name]):
                raise Bad()
            ops = [operand(k, a) for k, a in zip(OPS[name], args)]
        except Bad:
            bad.append(n)
            continue
        for o in ops:
            if o[0] == "label":
                uses.append((n, o[1]))
        prog.append((n, name, ops))
    for n, label in uses:
        if label not in labels:
            bad.append(n)
    if bad:
        print(f"error: line {min(bad)}")
        sys.exit(2)

    regs = [0] * 8
    data, calls = [], []
    pc, steps = 0, 0

    def val(o):
        return regs[o[1]] if o[0] == "reg" else o[1]

    def die(n):
        print(f"error: line {n}")
        sys.exit(1)

    while pc < len(prog):
        n, name, ops = prog[pc]
        if steps == 100000:
            die(n)
        steps += 1
        pc += 1
        if name in ("set", "add", "sub", "mul", "div", "mod"):
            if name == "set":
                r = val(ops[1])
            else:
                a, b = val(ops[1]), val(ops[2])
                if name == "add":
                    r = a + b
                elif name == "sub":
                    r = a - b
                elif name == "mul":
                    r = a * b
                else:
                    if b == 0:
                        die(n)
                    if name == "div":
                        r = abs(a) // abs(b)
                        r = r if (a >= 0) == (b >= 0) else -r
                    else:
                        r = abs(a) % abs(b)
                        r = r if a >= 0 else -r
            if not LO <= r <= HI:
                die(n)
            regs[ops[0][1]] = r
        elif name == "jmp":
            pc = labels[ops[0][1]]
        elif name == "jz":
            if val(ops[0]) == 0:
                pc = labels[ops[1][1]]
        elif name == "jnz":
            if val(ops[0]) != 0:
                pc = labels[ops[1][1]]
        elif name == "jlt":
            if val(ops[0]) < val(ops[1]):
                pc = labels[ops[2][1]]
        elif name == "push":
            if len(data) == 1000:
                die(n)
            data.append(val(ops[0]))
        elif name == "pop":
            if not data:
                die(n)
            regs[ops[0][1]] = data.pop()
        elif name == "call":
            if len(calls) == 1000:
                die(n)
            calls.append(pc)
            pc = labels[ops[0][1]]
        elif name == "ret":
            if not calls:
                die(n)
            pc = calls.pop()
        elif name == "print":
            print(val(ops[0]))
        elif name == "halt":
            break


main()
