import sys


def is_digits(s, lo=1, hi=None):
    return lo <= len(s) and (hi is None or len(s) <= hi) and all("0" <= c <= "9" for c in s)


def main():
    if len(sys.argv) != 2 or not is_digits(sys.argv[1], 4, 8):
        print("error: the code must be 4 to 8 digits")
        sys.exit(2)
    secret = sys.argv[1]
    clock = 0
    state = "locked"  # locked | unlocked | out
    until = 0  # when unlocked: auto-lock time; when out: lockout end
    wrong = 0
    errors = False
    out = []
    data = sys.stdin.buffer.read().decode("utf-8")
    lines = data.split("\n")
    if lines and lines[-1] == "":
        lines.pop()
    for n, raw in enumerate(lines, 1):
        words = raw.replace("\t", " ").replace("\r", " ").split(" ")
        words = [w for w in words if w != ""]
        if not words:
            continue
        cmd, args = words[0], words[1:]
        if cmd == "enter" and len(args) == 1 and is_digits(args[0]):
            if state == "out":
                out.append(f"locked out ({until - clock}s left)")
            elif state == "unlocked":
                out.append("already unlocked")
            elif args[0] == secret:
                state, until, wrong = "unlocked", clock + 30, 0
                out.append("unlocked")
            else:
                wrong += 1
                if wrong >= 3:
                    state, until, wrong = "out", clock + 60, 0
                    out.append("locked out for 60s")
                else:
                    out.append(f"wrong code ({3 - wrong} left)")
        elif cmd == "lock" and not args:
            if state == "unlocked":
                state = "locked"
                out.append("locked")
            else:
                out.append("already locked")
        elif cmd == "wait" and len(args) == 1 and is_digits(args[0]):
            clock += int(args[0])
            note = ""
            if state == "unlocked" and clock >= until:
                state = "locked"
                note = " (locked automatically)"
            elif state == "out" and clock >= until:
                state = "locked"
            out.append(f"time {clock}{note}")
        elif cmd == "change" and len(args) == 2 and is_digits(args[0]) and is_digits(args[1]):
            if state != "unlocked":
                out.append("unlock first")
            elif args[0] != secret:
                out.append("wrong code")
            elif not is_digits(args[1], 4, 8):
                out.append("error: the code must be 4 to 8 digits")
            else:
                secret = args[1]
                out.append("code changed")
        elif cmd == "status" and not args:
            if state == "unlocked":
                out.append(f"unlocked ({until - clock}s until it locks)")
            elif state == "out":
                out.append(f"locked out ({until - clock}s left)")
            else:
                out.append("locked")
        else:
            errors = True
            out.append(f"error: line {n}: bad command")
    sys.stdout.write("".join(l + "\n" for l in out))
    sys.exit(1 if errors else 0)


main()
