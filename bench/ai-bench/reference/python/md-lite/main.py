import sys


def esc(s):
    return s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;").replace('"', "&quot;").replace("'", "&#39;")


def safe(url):
    return url.startswith("http://") or url.startswith("https://") or url.startswith("#") or (url.startswith("/") and not url.startswith("//"))


def inline(t):
    out = []
    i, n = 0, len(t)
    while i < n:
        c = t[i]
        if c == "\\" and i + 1 < n and t[i + 1] in "\\`*[]()":
            out.append(esc(t[i + 1]))
            i += 2
            continue
        if c == "`":
            j = t.find("`", i + 1)
            if j >= 0:
                out.append("<code>" + esc(t[i + 1:j]) + "</code>")
                i = j + 1
                continue
            out.append("`")
            i += 1
            continue
        if t.startswith("**", i):
            j = t.find("**", i + 3)
            if j >= 0:
                out.append("<strong>" + esc(t[i + 2:j]) + "</strong>")
                i = j + 2
                continue
            out.append("**")
            i += 2
            continue
        if c == "*":
            j = t.find("*", i + 2)
            if j >= 0:
                out.append("<em>" + esc(t[i + 1:j]) + "</em>")
                i = j + 1
                continue
            out.append("*")
            i += 1
            continue
        if c == "[":
            j = t.find("]", i + 1)
            if j >= 0 and t.startswith("(", j + 1):
                k = j + 2
                while k < n and t[k] not in " \t)":
                    k += 1
                if k < n and t[k] == ")":
                    text, url = t[i + 1:j], t[j + 2:k]
                    out.append(f'<a href="{esc(url)}">{esc(text)}</a>' if safe(url) else esc(text))
                    i = k + 1
                    continue
            out.append("[")
            i += 1
            continue
        out.append(esc(c))
        i += 1
    return "".join(out)


def main():
    if len(sys.argv) != 1:
        print("error: usage: main < input.md")
        sys.exit(2)
    lines = sys.stdin.buffer.read().decode("utf-8").split("\n")
    out = []
    para, items = [], []

    def flush():
        if para:
            out.append("<p>" + inline(" ".join(para)) + "</p>")
            para.clear()
        if items:
            out.append("<ul>")
            out.extend("<li>" + inline(x) + "</li>" for x in items)
            out.append("</ul>")
            items.clear()

    for raw in lines:
        line = raw[:-1] if raw.endswith("\r") else raw
        line = line.strip(" \t")
        if line == "":
            flush()
            continue
        h = 0
        while h < len(line) and line[h] == "#":
            h += 1
        if 1 <= h <= 3 and line[h:h + 1] == " ":
            flush()
            out.append(f"<h{h}>" + inline(line[h + 1:].strip(" \t")) + f"</h{h}>")
            continue
        if line.startswith("- "):
            if para:
                out.append("<p>" + inline(" ".join(para)) + "</p>")
                para.clear()
            items.append(line[2:].strip(" \t"))
            continue
        if items:
            flush()
        para.append(line)
    flush()
    sys.stdout.write("".join(l + "\n" for l in out))


main()
