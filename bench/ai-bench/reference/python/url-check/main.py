import http.client
import socket
import sys
from urllib.parse import urljoin, urlsplit

REDIRECTS = {301, 302, 303, 307, 308}


def allowed(parts):
    return (parts.hostname or "").lower() == "localhost"


def check(url):
    if not (url.startswith("http://") or url.startswith("https://")):
        return "invalid"
    current = url
    for hop in range(11):
        parts = urlsplit(current)
        if parts.scheme not in ("http", "https"):
            return "error"
        if not allowed(parts):
            return "blocked"
        try:
            port = parts.port
        except ValueError:
            return "error"
        cls = http.client.HTTPSConnection if parts.scheme == "https" else http.client.HTTPConnection
        conn = cls(parts.hostname, port, timeout=10)
        path = parts.path or "/"
        if parts.query:
            path += "?" + parts.query
        try:
            conn.request("GET", path, headers={"Host": parts.netloc.rsplit("@", 1)[-1]})
            res = conn.getresponse()
            res.read()
            status, location = res.status, res.getheader("Location")
        except (OSError, http.client.HTTPException, socket.timeout):
            return "error"
        finally:
            conn.close()
        if status in REDIRECTS and location:
            current = urljoin(current, location)
            continue
        return str(status)
    return "error"


def main():
    urls = sys.argv[1:]
    if not urls:
        print("error: usage: main <url>...")
        sys.exit(2)
    for url in urls:
        print(f"{check(url)} {url}", flush=True)


main()
