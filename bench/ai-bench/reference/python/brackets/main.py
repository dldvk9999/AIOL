import sys

PAIRS = {")": "(", "]": "[", "}": "{"}

def check(line):
    stack = []
    for col, ch in enumerate(line, 1):
        if ch in "([{":
            stack.append((ch, col))
        elif ch in PAIRS:
            if not stack or stack[-1][0] != PAIRS[ch]:
                return f"error {col}"
            stack.pop()
    return f"error {stack[0][1]}" if stack else "ok"

def main():
    data = sys.stdin.buffer.read().decode("utf-8")
    if data == "":
        return
    lines = data.split("\n")
    if data.endswith("\n"):
        lines.pop()
    for line in lines:
        print(check(line.removesuffix("\r")))

main()
