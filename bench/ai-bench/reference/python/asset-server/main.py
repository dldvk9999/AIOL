import http.server
import os
import sys
from urllib.parse import unquote_to_bytes

ROOT = "public"
TYPES = {
    "html": "text/html; charset=utf-8", "htm": "text/html; charset=utf-8",
    "txt": "text/plain; charset=utf-8", "css": "text/css; charset=utf-8",
    "js": "text/javascript; charset=utf-8", "json": "application/json",
    "png": "image/png", "jpg": "image/jpeg", "jpeg": "image/jpeg", "gif": "image/gif",
    "svg": "image/svg+xml", "wasm": "application/wasm",
}
PLAIN = [("Content-Type", "text/plain; charset=utf-8")]


def content_type(path):
    name = path.rsplit("/", 1)[-1]
    ext = name.rsplit(".", 1)[1].lower() if "." in name else ""
    return TYPES.get(ext, "application/octet-stream")


def usage():
    print("error: usage: main <port>")
    sys.exit(2)


def find(raw):
    """The file a request path names inside `public`, or None."""
    path = unquote_to_bytes(raw.split("?", 1)[0]).decode("utf-8", "replace")
    if "\0" in path or ".." in path.split("/"):
        return None
    if path.endswith("/"):
        path += "index.html"
    root = os.path.realpath(ROOT)
    full = os.path.realpath(os.path.join(ROOT, path.lstrip("/")))
    if not full.startswith(root + os.sep):
        return None
    return (full, content_type(path)) if os.path.isfile(full) else None


class Handler(http.server.BaseHTTPRequestHandler):
    def send(self, status, body, headers=()):
        data = body if isinstance(body, bytes) else body.encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Connection", "close")
        for k, v in headers:
            self.send_header(k, v)
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        found = find(self.path)
        if found is None:
            return self.send(404, "not found", PLAIN)
        try:
            with open(found[0], "rb") as f:
                self.send(200, f.read(), [("Content-Type", found[1])])
        except OSError:
            self.send(404, "not found", PLAIN)

    def other(self):
        self.send(405, "method not allowed", PLAIN + [("Allow", "GET")])

    def __getattr__(self, name):
        if name.startswith("do_"):
            return self.other
        raise AttributeError(name)

    def log_message(self, *args):
        pass


def main():
    args = sys.argv[1:]
    if len(args) != 1 or not (args[0].isascii() and args[0].isdigit()) or not 1 <= int(args[0]) <= 65535:
        usage()
    http.server.HTTPServer(("127.0.0.1", int(args[0])), Handler).serve_forever()


main()
