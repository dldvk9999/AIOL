import json
import re
import sys
from http.server import BaseHTTPRequestHandler, HTTPServer
from urllib.parse import parse_qs

KEY = re.compile(r"[A-Za-z0-9._-]{1,64}")
store = {}  # key -> [value, version]
writes = 0


def is_port(s):
    return s.isascii() and s.isdigit() and len(s) <= 5 and 1 <= int(s) <= 65535


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def answer(self, status, body="", headers=None):
        data = body.encode("utf-8")
        self.send_response(status)
        for k, v in (headers or {}).items():
            self.send_header(k, v)
        if status != 204:
            self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        if status != 204:
            self.wfile.write(data)

    def body(self):
        n = int(self.headers.get("Content-Length") or 0)
        return self.rfile.read(n)

    def handle_any(self):
        global writes
        raw = self.body()
        path, _, query = self.path.partition("?")
        m = self.command
        if path == "/kv":
            if m != "GET":
                return self.answer(405, "method not allowed", {"Allow": "GET"})
            q = {k: v[-1] for k, v in parse_qs(query, keep_blank_values=True).items()}
            prefix = q.get("prefix", "")
            keys = sorted((k for k in store if k.startswith(prefix)), key=lambda k: k.encode())
            if "limit" in q:
                lim = q["limit"]
                if not (lim.isascii() and lim.isdigit() and len(lim) <= 4 and 1 <= int(lim) <= 1000):
                    return self.answer(400, "bad limit")
                keys = keys[: int(lim)]
            return self.answer(200, "".join(f"{k} {store[k][1]} {len(store[k][0].encode())}\n" for k in keys))
        if path == "/stats":
            if m != "GET":
                return self.answer(405, "method not allowed", {"Allow": "GET"})
            total = sum(len(v.encode()) for v, _ in store.values())
            return self.answer(200, json.dumps({"keys": len(store), "bytes": total, "writes": writes}, separators=(",", ":")), {"Content-Type": "application/json"})
        if not path.startswith("/kv/"):
            return self.answer(404, "not found")
        key = path[4:]
        if not KEY.fullmatch(key):
            return self.answer(400, "bad key")
        if m not in ("GET", "PUT", "DELETE"):
            return self.answer(405, "method not allowed", {"Allow": "GET, PUT, DELETE"})
        cur = store.get(key)
        if m == "GET":
            if cur is None:
                return self.answer(404, "not found")
            return self.answer(200, cur[0], {"ETag": f'"{cur[1]}"'})
        if m == "PUT" and len(raw) > 1000:
            return self.answer(413, "too large")
        want = self.headers.get("If-Match")
        if want is not None and (cur is None or want != f'"{cur[1]}"'):
            return self.answer(412, "version mismatch")
        if m == "PUT":
            value = raw.decode("utf-8", "replace")
            writes += 1
            if cur is None:
                store[key] = [value, 1]
                return self.answer(201, "created", {"ETag": '"1"'})
            store[key] = [value, cur[1] + 1]
            return self.answer(200, "updated", {"ETag": f'"{cur[1] + 1}"'})
        if cur is None:
            return self.answer(404, "not found")
        del store[key]
        writes += 1
        return self.answer(204)

    do_GET = do_PUT = do_DELETE = do_POST = do_PATCH = handle_any


def main():
    if len(sys.argv) != 2 or not is_port(sys.argv[1]):
        print("error: usage: main <port>")
        sys.exit(2)
    HTTPServer(("127.0.0.1", int(sys.argv[1])), Handler).serve_forever()


main()
