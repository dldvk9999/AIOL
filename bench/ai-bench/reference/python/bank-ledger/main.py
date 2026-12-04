import json, os, re, sys
from decimal import Decimal

FILE = "ledger.txt"
NAME = re.compile(r"[a-z0-9]{1,20}")
AMOUNT = re.compile(r"[0-9]+(\.[0-9]{1,2})?")

def fail(msg, code):
    print(msg, file=sys.stderr)
    sys.exit(code)

def amount(s):
    if not AMOUNT.fullmatch(s) or Decimal(s) == 0:
        fail("error: invalid arguments", 2)
    return Decimal(s)

def name(s):
    if not NAME.fullmatch(s):
        fail("error: invalid arguments", 2)
    return s

def main():
    bal = {k: Decimal(v) for k, v in json.load(open(FILE)).items()} if os.path.exists(FILE) else {}
    args = sys.argv[1:]
    cmd, rest = (args[0], args[1:]) if args else ("", [])
    out = []
    if cmd in ("deposit", "withdraw") and len(rest) == 2:
        who, amt = name(rest[0]), amount(rest[1])
        new = bal.get(who, Decimal(0)) + (amt if cmd == "deposit" else -amt)
        if new < 0:
            fail("error: insufficient funds", 1)
        bal[who] = new
        out.append(f"{who} {new:.2f}")
    elif cmd == "transfer" and len(rest) == 3:
        src, dst, amt = name(rest[0]), name(rest[1]), amount(rest[2])
        if src == dst:
            fail("error: invalid arguments", 2)
        if bal.get(src, Decimal(0)) < amt:
            fail("error: insufficient funds", 1)
        bal[src] = bal.get(src, Decimal(0)) - amt
        bal[dst] = bal.get(dst, Decimal(0)) + amt
        out += [f"{src} {bal[src]:.2f}", f"{dst} {bal[dst]:.2f}"]
    elif cmd == "balance" and not rest:
        for k in sorted(bal):
            if bal[k] != 0:
                out.append(f"{k} {bal[k]:.2f}")
        out.append(f"total {sum(bal.values(), Decimal(0)):.2f}")
    else:
        fail("error: invalid arguments", 2)
    json.dump({k: str(v) for k, v in bal.items()}, open(FILE, "w"))
    print("\n".join(out))

main()
