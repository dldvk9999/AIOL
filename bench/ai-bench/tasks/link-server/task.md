# link-server

Write an HTTP server for short links, kept in memory. It is started as `main <port> <token>`, listens on `127.0.0.1` at that port, and answers requests until it is stopped. `<port>` is a port number from 1 to 65535 (digits only) and `<token>`, the administrator's secret, is 8 to 64 letters `A-Z` `a-z` and digits. With anything else (or another number of arguments), print `error: usage: main <port> <token>` and exit with code 2. Everything the program prints, error messages included, goes to standard output.

## Requests

The path is matched as sent, without the query (the part from `?` on). A code is 1 to 32 characters, each `a-z`, a digit or `-`.

`POST /links` makes a short link. The body is the address.

- The address must start with `http://` or `https://`, have at least one character after that, be at most 2000 bytes, and have only the characters `!` to `~` (printable ASCII: no spaces, no control characters, nothing beyond ASCII). Otherwise: `400` `bad url`.
- Then the query may choose the code: `code=<code>` (`%XX` and `+` are decoded), which must be 2 to 32 characters, each `a-z`, a digit or `-` (otherwise `400` `bad code`), and not in use (otherwise `409` `code taken`; `links` is always in use). Without `code`, the server picks `l<n>` with a counter `n` that starts at 1 and goes up by one each time it picks; a code that is in use is skipped, and the counter never goes back.
- The answer is `201` with the code as the body and the header `Location: /<code>`.

`/<code>`:

- `GET`: `302` with the header `Location: <address>` and an empty body; it counts a visit. A code with no link gets `404` `not found`.
- `DELETE` needs the header `Authorization: Bearer <token>`. Without that header, or if it does not start with `Bearer `, the answer is `401` `unauthorized` with the header `WWW-Authenticate: Bearer`; with another token, `403` `forbidden`. Then a code with no link gets `404` `not found`; otherwise the link is removed (its code can be chosen again) and the answer is `204` with no body.
- Any other method: `405` `method not allowed` with the header `Allow: GET, DELETE`.

`/<code>/stats`: `GET` gets `200` with the header `Content-Type: application/json` and the body `{"code":"<code>","url":"<address>","visits":<n>}` with no spaces, where `"` and `\` in the address are written `\"` and `\\`. A code with no link gets `404` `not found`. Any other method: `405` with `Allow: GET`.

`/links` with another method than `POST`: `405` `method not allowed` with `Allow: POST`. Any other path gets `404` `not found`, whatever the method.

The bodies above are exact, with no line feed at the end. The tests check the status, the body, and the headers `Location`, `Allow` and `WWW-Authenticate` (and `Content-Type` for `/stats`).

## Example

Started as `main 8080 s3cretTok3n`:

```
POST /links  body "https://example.com/a?b=1"      -> 201 l1   Location: /l1
POST /links?code=docs  body "https://docs.example" -> 201 docs Location: /docs
GET /l1                                             -> 302      Location: https://example.com/a?b=1
GET /l1/stats      -> 200 {"code":"l1","url":"https://example.com/a?b=1","visits":1}
DELETE /docs                                        -> 401 unauthorized
DELETE /docs  Authorization: Bearer s3cretTok3n     -> 204
POST /links  body "javascript:alert(1)"             -> 400 bad url
```
