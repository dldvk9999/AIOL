# pkg-search

A command-line client for a package index's HTTP API.

```
main <base-url> <query> [<limit>]
```

- `<base-url>` is the API's base URL, such as `http://127.0.0.1:8080` (plain `http`, no trailing `/`).
- `<query>` is any text. It may contain spaces, `&`, `#`, `+`, `=`, `%`, `/` and non-ASCII letters.
- `<limit>` is a whole number from 1 to 100, written in decimal digits only. The default is 5.

## Requests

Send `GET <base-url>/search?q=<query>&page=<n>`, first with page 1. The server must receive
exactly `<query>` (UTF-8) as the value of `q` and `<n>` as the value of `page`, and no other
parameters. So `<query>` has to be percent-encoded: `&`, `#`, `+`, `=`, `%`, `/`, spaces and
non-ASCII letters must not reach the server as they are.

A successful response has status 200 and a JSON object as its body:

```json
{"packages": [{"name": "left-pad", "version": "1.3.0", "downloads": 2400}], "next": 2}
```

`next` is the next page to request. It is `null` or missing on the last page. Keys other than
these are ignored. Request at most 10 pages: if the 10th page you get still has a `next`, that is
an error.

If a request gets status 503, send the same request once more. If that answer is not 200 either,
it is treated like any other status.

## Output

A package name can appear on more than one page; only its first appearance counts.

Print the `<limit>` packages with the most downloads (most first, ties by name in byte order),
one per line as `<name> <version> <downloads>`, then a line `total <count>` with the number of
different names. If there are no packages at all, print only `no packages`.

## Errors

On any error print nothing to standard output, print a message starting with `error:` to
standard error, and exit with:

- code 2: the wrong number of arguments, or a bad `<limit>`;
- code 1: status 404 (`error: not found`), any other status that is not 200 (`error: status <code>`),
  no connection (`error: network`), more than 10 pages (`error: too many pages`), or a body that is
  not as described above (`error: bad response`). A body is not as described if it is not JSON,
  not an object, has no `packages` list, has a package that is not an object with a string `name`,
  a string `version` and a `downloads` that is a whole number of 0 or more written without `.` or
  an exponent, or has a `next` that is not `null` and not such a number.

Only standard output and the exit code are checked.

## Example

If the server answers `/search?q=pad&page=1` with

```json
{"packages": [{"name": "left-pad", "version": "1.3.0", "downloads": 2400},
              {"name": "pad-it", "version": "0.2.1", "downloads": 310}], "next": 2}
```

and `/search?q=pad&page=2` with

```json
{"packages": [{"name": "right-pad", "version": "2.0.0", "downloads": 2400},
              {"name": "left-pad", "version": "9.9.9", "downloads": 1}], "next": null}
```

then `main http://127.0.0.1:8080 pad 2` prints

```
left-pad 1.3.0 2400
right-pad 2.0.0 2400
total 3
```
