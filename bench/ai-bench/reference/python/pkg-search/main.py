import json
import sys
import urllib.error
import urllib.parse
import urllib.request


class Fail(Exception):
    def __init__(self, msg, code=1):
        self.msg, self.code = msg, code


def reject(c):
    raise ValueError(f"{c} is not JSON")


def whole(x):
    return type(x) is int and x >= 0


def fetch(base, query, page):
    url = f"{base}/search?q={urllib.parse.quote(query, safe='')}&page={page}"
    for attempt in range(2):
        try:
            with urllib.request.urlopen(url, timeout=10) as r:
                status, body = r.status, r.read()
        except urllib.error.HTTPError as e:
            status, body = e.code, b""
        except (urllib.error.URLError, OSError):
            raise Fail("network")
        if status == 503 and attempt == 0:
            continue
        break
    if status == 404:
        raise Fail("not found")
    if status != 200:
        raise Fail(f"status {status}")
    try:
        doc = json.loads(body.decode("utf-8"), parse_constant=reject)
    except (ValueError, UnicodeDecodeError):
        raise Fail("bad response")
    if not isinstance(doc, dict) or not isinstance(doc.get("packages"), list):
        raise Fail("bad response")
    for p in doc["packages"]:
        if not (isinstance(p, dict) and isinstance(p.get("name"), str) and isinstance(p.get("version"), str) and whole(p.get("downloads"))):
            raise Fail("bad response")
    nxt = doc.get("next")
    if nxt is not None and not whole(nxt):
        raise Fail("bad response")
    return doc["packages"], nxt


def main():
    args = sys.argv[1:]
    if len(args) not in (2, 3):
        raise Fail("usage: main <base-url> <query> [<limit>]", 2)
    base, query = args[0], args[1]
    limit = 5
    if len(args) == 3:
        s = args[2]
        if not (s.isascii() and s.isdigit()) or not 1 <= int(s) <= 100:
            raise Fail("limit must be 1 to 100", 2)
        limit = int(s)
    seen = {}
    page, pages = 1, 0
    while True:
        pages += 1
        packages, nxt = fetch(base, query, page)
        for p in packages:
            seen.setdefault(p["name"], p)
        if nxt is None:
            break
        if pages == 10:
            raise Fail("too many pages")
        page = nxt
    if not seen:
        print("no packages")
        return
    top = sorted(seen.values(), key=lambda p: (-p["downloads"], p["name"].encode("utf-8")))[:limit]
    for p in top:
        print(f"{p['name']} {p['version']} {p['downloads']}")
    print(f"total {len(seen)}")


try:
    main()
except Fail as f:
    print(f"error: {f.msg}", file=sys.stderr)
    sys.exit(f.code)
