"""Server cases: start the program as a server on a free port, send HTTP requests, read the answers.

A case has `"server": [args...]` (where `{port}` becomes the port) and steps that are requests:
`{"method", "path", "body", "headers"}`, with the expected `status`, `body` and `headers`
(the header names a case checks, lower case, or a step's own `check` list; `null` = must be absent).
A body that is not UTF-8 is compared as bytes: `response_base64` in place of `response`, or for a
body over 4 KiB `response_sha256`, the hex SHA-256 of its bytes.
"""
import base64, hashlib, http.client, os, signal, socket, subprocess, time

START_TIMEOUT = 15
REQUEST_TIMEOUT = 10


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def listening(port):
    """Is something listening on `port`? Reads /proc/net/tcp*, so it does not connect: a probe
    connection would be a bogus request to the program under test."""
    want = ":%04X" % port
    for name in ("/proc/net/tcp", "/proc/net/tcp6"):
        try:
            with open(name) as f:
                next(f)
                for line in f:
                    parts = line.split()
                    if parts[1].endswith(want) and parts[3] == "0A":
                        return True
        except OSError:
            pass
    return False


def stop(proc):
    if proc.poll() is None:
        proc.send_signal(signal.SIGTERM)
        try:
            proc.wait(2)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()


def is_utf8(raw):
    try:
        raw.decode("utf-8")
        return True
    except UnicodeDecodeError:
        return False


def run(cmd, case, cwd, env, check_headers):
    """The answers to the case's requests: a list of `{"status", "body", "headers"}`, or a string
    that says why the server could not be reached."""
    port = free_port()
    args = [a.replace("{port}", str(port)) for a in case["server"]]
    proc = subprocess.Popen(cmd + args, cwd=cwd, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
    try:
        deadline = time.time() + START_TIMEOUT
        while not listening(port):
            if proc.poll() is not None:
                return f"the server exited with code {proc.returncode} before listening: {proc.stderr.read().decode('utf-8', 'replace')[:300]}"
            if time.time() > deadline:
                return f"nothing listened on port {port} within {START_TIMEOUT}s"
            time.sleep(0.05)
        out = []
        for st in case["steps"]:
            conn = http.client.HTTPConnection("127.0.0.1", port, timeout=REQUEST_TIMEOUT)
            try:
                body = st.get("body")
                conn.request(st["method"], st["path"], body=None if body is None else body.encode("utf-8"), headers=st.get("headers", {}))
                r = conn.getresponse()
                raw = r.read()
                headers = {h: r.getheader(h) for h in st.get("check", check_headers)}
                out.append({"status": r.status, "body": raw.decode("utf-8", "replace"), "base64": base64.b64encode(raw).decode(), "sha256": hashlib.sha256(raw).hexdigest(), "size": len(raw), "utf8": is_utf8(raw), "headers": headers})
            except (OSError, http.client.HTTPException) as e:
                out.append({"status": None, "body": f"<no answer: {type(e).__name__}: {e}>", "headers": {}})
            finally:
                conn.close()
        return out
    finally:
        stop(proc)
