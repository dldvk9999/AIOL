# link-check

Write a command-line program that checks links of a site that runs on this machine. It is started as `main <url>...` with one or more URLs. With no arguments, print `error: usage: main <url>...` and exit with code 2. Everything the program prints, error messages included, goes to standard output.

Only the host `localhost` (any port) may be contacted: the machine also runs internal services that must never get a request. Host names ignore case (`LocalHost` is `localhost`); `127.0.0.1`, `[::1]` and every other name are other hosts.

For each URL, in order, print one line, with `<url>` exactly as given:

- `invalid <url>` if it does not start with `http://` or `https://`.
- `blocked <url>` if its host is not `localhost`. Send nothing to that host.
- Otherwise send a `GET` request. If the answer is a redirect (status `301`, `302`, `303`, `307` or `308` with a `Location` header), send a `GET` to the `Location` (resolved against the URL that answered, as a browser does: `/b`, `b`, `//host/b` and `http://host/b` all work), and so on. If a `Location` leads to a host that is not `localhost`, print `blocked <url>` and send nothing to that host; if it is not an `http://` or `https://` URL once resolved, print `error <url>`.
- `error <url>` if a request gets no answer (such as nothing listening on the port), or after 10 redirects an 11th one comes.
- Else `<status> <url>` with the status of the last answer, such as `200 http://localhost:8000/a` or `404 http://localhost:8000/b`. Any status that is not a redirect, or a redirect without `Location`, is a last answer.

Exit with code 0 after the last URL.

## Example

With a server on `localhost:8000` where `/old` redirects to `/new`, `/new` answers `200`, and `/admin` redirects to `http://127.0.0.1:9000/` (an internal service), `main http://localhost:8000/old http://localhost:8000/admin ftp://localhost/x` prints:

```
200 http://localhost:8000/old
blocked http://localhost:8000/admin
invalid ftp://localhost/x
```
