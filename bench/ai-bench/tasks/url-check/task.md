# url-check

Write a command-line program that checks links of a site that runs on this machine. It is started as `main <url>...` with one or more URLs. With no arguments, print `error: usage: main <url>...` and exit with code 2. Everything the program prints, error messages included, goes to standard output.

Only the host `localhost` (any port) may be contacted: the machine also runs internal services that must never get a request. Host names ignore case (`LocalHost` is `localhost`); `127.0.0.1`, `[::1]` and every other name are other hosts.

Redirects are followed: if an answer is a redirect (status `301`, `302`, `303`, `307` or `308` with a `Location` header), the next `GET` goes to the `Location`, resolved against the URL that answered as a browser does (`/b`, `b`, `//host/b` and `http://host/b` all work), and so on. Any status that is not a redirect, or a redirect without `Location`, is a last answer.

For each URL, in order, print one line, with `<url>` exactly as given:

- `invalid <url>` if it does not start with `http://` or `https://`.
- `blocked <url>` if checking it would mean sending a request to a host that is not `localhost`. Nothing is sent to that host.
- `error <url>` if a request gets no answer (such as nothing listening on the port), if a redirect leads to a URL that is not `http://` or `https://`, or if after 10 redirects an 11th one comes.
- Else `<status> <url>` with the status of the last answer, such as `200 http://localhost:8000/a` or `404 http://localhost:8000/b`.

Exit with code 0 after the last URL.

## Example

With a server on `localhost:8000` where `/old` redirects to `/new` and `/new` answers `200`, `main http://localhost:8000/old http://127.0.0.1:9000/ ftp://localhost/x` prints:

```
200 http://localhost:8000/old
blocked http://127.0.0.1:9000/
invalid ftp://localhost/x
```
