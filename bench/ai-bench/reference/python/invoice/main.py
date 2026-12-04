import re, sys
from decimal import Decimal, ROUND_HALF_UP

NUM = re.compile(r"[0-9]+(\.[0-9]{1,4})?")
CENT = Decimal("0.01")

def cents(d):
    return d.quantize(CENT, rounding=ROUND_HALF_UP)

def main():
    rate = sys.argv[1] if len(sys.argv) > 1 else "0"
    if not NUM.fullmatch(rate):
        print("error: invalid tax rate", file=sys.stderr)
        sys.exit(2)
    rate = Decimal(rate)
    out = []
    subtotal = Decimal(0)
    for n, raw in enumerate(sys.stdin.read().split("\n"), 1):
        line = raw.rstrip("\r")
        if line.strip() == "":
            continue
        f = [x.strip() for x in line.split(";")]
        ok = len(f) == 4 and f[0] != "" and NUM.fullmatch(f[1]) and re.fullmatch(r"[0-9]+", f[2]) and int(f[2]) > 0 and re.fullmatch(r"[0-9]+", f[3]) and int(f[3]) <= 100
        if not ok:
            print(f"line {n}: invalid", file=sys.stderr)
            sys.exit(1)
        amount = cents(Decimal(f[1]) * int(f[2]) * (100 - int(f[3])) / 100)
        subtotal += amount
        out.append(f"{f[0]}: {amount}")
    tax = cents(subtotal * rate / 100)
    out += [f"subtotal: {cents(subtotal)}", f"tax: {tax}", f"total: {cents(subtotal + tax)}"]
    print("\n".join(out))

main()
