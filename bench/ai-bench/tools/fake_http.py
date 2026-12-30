"""A local HTTP server for tasks whose program calls an HTTP API (`"http"` in a case).

A case lists routes:

    "http": [{"path": "/search", "query": {"q": "rust", "page": "1"},
              "responses": [{"status": 503, "body": ""}, {"status": 200, "body": "{...}"}]}]

A GET whose path is `path` and whose decoded query parameters are exactly `query` (no more,
no fewer, each once) gets the route's responses in order; the last one repeats. Anything else
gets 404. A response may carry `"headers"` (such as a redirect's `Location`). In a step's
arguments and in response headers, `{base}` becomes the server's base URL, `{dead}` a URL on a
port where nothing listens and `{internal}` the base URL of the case's internal service (see
`"internal"` in run.py), which answers anything and counts the requests it got. A case's
`"host"` (such as `localhost`) names the server in `{base}` and `{dead}` instead of 127.0.0.1.
"""
import http.server, socket, threading, urllib.parse


class FakeHttp:
    def __init__(self, routes, host="127.0.0.1", catch_all=None):
        self.routes = [dict(r, served=0) for r in routes]
        self.host = host
        self.catch_all = catch_all
        self.subst = {}
        self.hits = 0
        server = self

        class Handler(http.server.BaseHTTPRequestHandler):
            def answer_any(self):
                server.hits += 1
                status, body, headers = server.answer(self.path)
                data = body.encode("utf-8")
                self.send_response(status)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(data)))
                self.send_header("Connection", "close")
                for k, v in headers.items():
                    if server.subst:
                        v = substitute([v], server.subst["{base}"], server.subst["{dead}"], server.subst["{internal}"])[0]
                    self.send_header(k, v)
                self.end_headers()
                self.wfile.write(data)

            do_GET = do_POST = do_HEAD = do_PUT = do_DELETE = answer_any

            def log_message(self, *args):
                pass

        self.httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.httpd.daemon_threads = True
        self.thread = threading.Thread(target=self.httpd.serve_forever, daemon=True)

    def answer(self, target):
        if self.catch_all is not None:
            return self.catch_all[0], self.catch_all[1], {}
        path, _, qs = target.partition("?")
        try:
            pairs = urllib.parse.parse_qsl(qs, keep_blank_values=True, strict_parsing=bool(qs), errors="strict")
        except (ValueError, UnicodeDecodeError):
            return 404, '{"error": "bad query"}', {}
        for r in self.routes:
            if r["path"] == path and sorted(pairs) == sorted(r.get("query", {}).items()):
                res = r["responses"][min(r["served"], len(r["responses"]) - 1)]
                r["served"] += 1
                return res["status"], res.get("body", ""), res.get("headers", {})
        return 404, '{"error": "no such route"}', {}

    def __enter__(self):
        self.thread.start()
        return self

    def __exit__(self, *exc):
        self.httpd.shutdown()
        self.httpd.server_close()

    @property
    def base(self):
        return f"http://{self.host}:{self.httpd.server_address[1]}"


def dead_url(host="127.0.0.1"):
    s = socket.socket()
    s.bind(("127.0.0.1", 0))
    port = s.getsockname()[1]
    s.close()
    return f"http://{host}:{port}"


def no_proxy_env(env):
    """The programs must reach 127.0.0.1 directly, whatever proxy the machine uses."""
    env = dict(env)
    for k in ("http_proxy", "https_proxy", "HTTP_PROXY", "HTTPS_PROXY", "all_proxy", "ALL_PROXY"):
        env.pop(k, None)
    env["NO_PROXY"] = env["no_proxy"] = "127.0.0.1,localhost"
    return env


def port_of(url):
    return url.rsplit(":", 1)[1] if url else ""


def substitute(args, base, dead, internal=""):
    """`{base}`, `{dead}` and `{internal}` as above; `{port}` and `{iport}` are the ports of
    `{base}` and `{internal}` alone (for URLs such as `http://user@127.0.0.1:{iport}/`)."""
    out = []
    for a in args:
        a = a.replace("{base}", base).replace("{dead}", dead).replace("{internal}", internal)
        out.append(a.replace("{port}", port_of(base)).replace("{iport}", port_of(internal)))
    return out
