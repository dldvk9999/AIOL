"""A local HTTP server for tasks whose program calls an HTTP API (`"http"` in a case).

A case lists routes:

    "http": [{"path": "/search", "query": {"q": "rust", "page": "1"},
              "responses": [{"status": 503, "body": ""}, {"status": 200, "body": "{...}"}]}]

A GET whose path is `path` and whose decoded query parameters are exactly `query` (no more,
no fewer, each once) gets the route's responses in order; the last one repeats. Anything else
gets 404. In a step's arguments, `{base}` becomes the server's base URL and `{dead}` a URL on
a port where nothing listens.
"""
import http.server, socket, threading, urllib.parse


class FakeHttp:
    def __init__(self, routes):
        self.routes = [dict(r, served=0) for r in routes]
        server = self

        class Handler(http.server.BaseHTTPRequestHandler):
            def do_GET(self):
                status, body = server.answer(self.path)
                data = body.encode("utf-8")
                self.send_response(status)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(data)))
                self.send_header("Connection", "close")
                self.end_headers()
                self.wfile.write(data)

            def log_message(self, *args):
                pass

        self.httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.httpd.daemon_threads = True
        self.thread = threading.Thread(target=self.httpd.serve_forever, daemon=True)

    def answer(self, target):
        path, _, qs = target.partition("?")
        try:
            pairs = urllib.parse.parse_qsl(qs, keep_blank_values=True, strict_parsing=bool(qs), errors="strict")
        except (ValueError, UnicodeDecodeError):
            return 404, '{"error": "bad query"}'
        for r in self.routes:
            if r["path"] == path and sorted(pairs) == sorted(r["query"].items()):
                res = r["responses"][min(r["served"], len(r["responses"]) - 1)]
                r["served"] += 1
                return res["status"], res["body"]
        return 404, '{"error": "no such route"}'

    def __enter__(self):
        self.thread.start()
        return self

    def __exit__(self, *exc):
        self.httpd.shutdown()
        self.httpd.server_close()

    @property
    def base(self):
        return f"http://127.0.0.1:{self.httpd.server_address[1]}"


def dead_url():
    s = socket.socket()
    s.bind(("127.0.0.1", 0))
    port = s.getsockname()[1]
    s.close()
    return f"http://127.0.0.1:{port}"


def no_proxy_env(env):
    """The programs must reach 127.0.0.1 directly, whatever proxy the machine uses."""
    env = dict(env)
    for k in ("http_proxy", "https_proxy", "HTTP_PROXY", "HTTPS_PROXY", "all_proxy", "ALL_PROXY"):
        env.pop(k, None)
    env["NO_PROXY"] = env["no_proxy"] = "127.0.0.1,localhost"
    return env


def substitute(args, base, dead):
    return [a.replace("{base}", base).replace("{dead}", dead) for a in args]
