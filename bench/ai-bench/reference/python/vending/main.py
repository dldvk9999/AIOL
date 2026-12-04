import sys

ITEMS = {"A1": ("cola", 150), "A2": ("chips", 120), "B1": ("gum", 65)}
COINS = [200, 100, 25, 10, 5]

def change(amount):
    parts = [f"change {amount}"]
    for c in COINS:
        while amount >= c:
            parts.append(str(c))
            amount -= c
    return " ".join(parts)

def main():
    stock = {k: 2 for k in ITEMS}
    credit = 0
    out = []
    for raw in sys.stdin.read().split("\n"):
        words = raw.strip().split()
        if not words:
            continue
        cmd, args = words[0], words[1:]
        if cmd == "insert" and len(args) == 1:
            if args[0] in ("5", "10", "25", "100", "200"):
                credit += int(args[0])
                out.append(f"credit {credit}")
            else:
                out.append(f"rejected {args[0]}")
        elif cmd == "select" and len(args) == 1:
            code = args[0]
            if code not in ITEMS:
                out.append(f"unknown {code}")
            elif stock[code] == 0:
                out.append(f"sold out {code}")
            elif credit < ITEMS[code][1]:
                out.append(f"need {ITEMS[code][1] - credit}")
            else:
                stock[code] -= 1
                out.append(f"vend {ITEMS[code][0]}")
                out.append(change(credit - ITEMS[code][1]))
                credit = 0
        elif cmd == "refund" and not args:
            out.append(change(credit))
            credit = 0
        else:
            out.append("error: unknown command")
    out.append("stock " + " ".join(f"{k}={stock[k]}" for k in ITEMS))
    print("\n".join(out))

main()
