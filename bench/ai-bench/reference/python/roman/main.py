import sys

VALS = [(1000, "M"), (900, "CM"), (500, "D"), (400, "CD"), (100, "C"), (90, "XC"), (50, "L"), (40, "XL"), (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")]

def to_roman(n):
    out = ""
    for v, s in VALS:
        while n >= v:
            out += s
            n -= v
    return out

def from_roman(s):
    single = {"I": 1, "V": 5, "X": 10, "L": 50, "C": 100, "D": 500, "M": 1000}
    if s == "" or any(c not in single for c in s):
        return None
    total = 0
    for i, c in enumerate(s):
        v = single[c]
        if i + 1 < len(s) and single[s[i + 1]] > v:
            total -= v
        else:
            total += v
    return total if 1 <= total <= 3999 and to_roman(total) == s else None

def main():
    if len(sys.argv) != 2:
        print("usage: roman <number|numeral>", file=sys.stderr)
        sys.exit(2)
    a = sys.argv[1]
    if a.isascii() and a.isdigit():
        n = int(a)
        if 1 <= n <= 3999:
            print(to_roman(n))
            return
    else:
        v = from_roman(a)
        if v is not None:
            print(v)
            return
    print("error: invalid input", file=sys.stderr)
    sys.exit(1)

main()
