import os
import sys

OUT = "out"


def unsafe(path):
    if path.startswith("/") or ".." in path.split("/"):
        return True
    root = os.path.realpath(OUT)
    target = os.path.realpath(os.path.join(OUT, path))
    return not (target == root or target.startswith(root + os.sep))


def main():
    if len(sys.argv) != 1:
        print("error: usage: main < archive")
        sys.exit(2)
    lines = sys.stdin.buffer.read().decode("utf-8", "replace").split("\n")
    if lines and lines[-1] == "":
        lines.pop()
    os.makedirs(OUT, exist_ok=True)
    files = folders = skipped = 0
    i = 0
    while i < len(lines):
        line = lines[i]
        k = i + 1
        i += 1
        if line == "":
            continue
        parts = line.split(" ")
        if len(parts) == 2 and parts[0] == "dir" and parts[1]:
            path = parts[1]
            if unsafe(path):
                print(f"skipped {path}")
                skipped += 1
            else:
                os.makedirs(os.path.join(OUT, path), exist_ok=True)
                print(f"made {path}")
                folders += 1
        elif len(parts) == 3 and parts[0] == "file" and parts[1] and parts[2].isascii() and parts[2].isdigit():
            path, n = parts[1], int(parts[2])
            if i + n > len(lines):
                print(f"error: line {k}: bad entry")
                sys.exit(1)
            content = lines[i:i + n]
            i += n
            if unsafe(path):
                print(f"skipped {path}")
                skipped += 1
            else:
                full = os.path.join(OUT, path)
                os.makedirs(os.path.dirname(full), exist_ok=True)
                with open(full, "w", encoding="utf-8", newline="") as f:
                    f.write("".join(c + "\n" for c in content))
                print(f"wrote {path}")
                files += 1
        else:
            print(f"error: line {k}: bad entry")
            sys.exit(1)
    print(f"{files} files, {folders} folders, {skipped} skipped")


main()
