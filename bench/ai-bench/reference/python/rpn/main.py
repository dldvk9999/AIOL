import re, sys

def fail(msg):
    print("error: " + msg, file=sys.stderr)
    sys.exit(1)

def main():
    stack = []
    for t in sys.argv[1:]:
        if re.fullmatch(r"-?[0-9]+", t):
            stack.append(int(t))
        elif t in ("+", "-", "*", "/", "%"):
            if len(stack) < 2:
                fail("malformed expression")
            b, a = stack.pop(), stack.pop()
            if t in "/%" and b == 0:
                fail("division by zero")
            if t == "+": r = a + b
            elif t == "-": r = a - b
            elif t == "*": r = a * b
            elif t == "/":
                r = abs(a) // abs(b)
                r = r if (a >= 0) == (b >= 0) else -r
            else:
                r = abs(a) % abs(b)
                r = r if a >= 0 else -r
            stack.append(r)
        else:
            fail("unknown token " + t)
    if len(stack) != 1:
        fail("malformed expression")
    print(stack[0])

main()
