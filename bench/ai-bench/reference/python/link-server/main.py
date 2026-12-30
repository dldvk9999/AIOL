import re
import sys
from http.server import BaseHTTPRequestHandler, HTTPServer
from urllib.parse import parse_qs

CODE = re.compile(r"[a-z0-9-]{1,32}")
CUSTOM = re.compile(r"[a-z0-9-]{2,32}")
TOKEN = re.compile(r"[A-Za-z0-9]{8,64}")
links = {}  # code -> [url, visits]
counter = 1
token = ""


def is_port(s):
    return s.isascii() and s.isdigit() and len(s) <= 5 and 1 <= int(s) <= 65535


def good_url(u):
    if not (u.startswith("http://") or u.startswith("https://")):
        return False
    rest = u[8:] if u.startswith("https://") else u[7:]
    return rest != "" and len(u.encode()) <= 2000 and all("!" <= c <= "~" for c in u)


def jstr(s):
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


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

    def handle_any(self):
        global counter
        n = int(self.headers.get("Content-Length") or 0)
        body = self.rfile.read(n).decode("utf-8", "replace")
        path, _, query = self.path.partition("?")
        m = self.command
        if path == "/links":
            if m != "POST":
                return self.answer(405, "method not allowed", {"Allow": "POST"})
            if not good_url(body):
                return self.answer(400, "bad url")
            q = {k: v[-1] for k, v in parse_qs(query, keep_blank_values=True).items()}
            if "code" in q:
                code = q["code"]
                if not CUSTOM.fullmatch(code):
                    return self.answer(400, "bad code")
                if code in links or code == "links":
                    return self.answer(409, "code taken")
            else:
                while f"l{counter}" in links:
                    counter += 1
                code = f"l{counter}"
                counter += 1
            links[code] = [body, 0]
            return self.answer(201, code, {"Location": f"/{code}"})
        parts = path[1:].split("/")
        if not path.startswith("/") or not CODE.fullmatch(parts[0]) or len(parts) > 2 or (len(parts) == 2 and parts[1] != "stats"):
            return self.answer(404, "not found")
        code = parts[0]
        if len(parts) == 2:
            if m != "GET":
                return self.answer(405, "method not allowed", {"Allow": "GET"})
            if code not in links:
                return self.answer(404, "not found")
            url, visits = links[code]
            return self.answer(200, f'{{"code":{jstr(code)},"url":{jstr(url)},"visits":{visits}}}', {"Content-Type": "application/json"})
        if m == "GET":
            if code not in links:
                return self.answer(404, "not found")
            links[code][1] += 1
            return self.answer(302, "", {"Location": links[code][0]})
        if m == "DELETE":
            auth = self.headers.get("Authorization")
            if auth is None or not auth.startswith("Bearer "):
                return self.answer(401, "unauthorized", {"WWW-Authenticate": "Bearer"})
            if auth[len("Bearer "):] != token:
                return self.answer(403, "forbidden")
            if code not in links:
                return self.answer(404, "not found")
            del links[code]
            return self.answer(204)
        return self.answer(405, "method not allowed", {"Allow": "GET, DELETE"})

    do_GET = do_PUT = do_DELETE = do_POST = do_PATCH = handle_any


def main():
    global token
    if len(sys.argv) != 3 or not is_port(sys.argv[1]) or not TOKEN.fullmatch(sys.argv[2]):
        print("error: usage: main <port> <token>")
        sys.exit(2)
    token = sys.argv[2]
    HTTPServer(("127.0.0.1", int(sys.argv[1])), Handler).serve_forever()


main()
