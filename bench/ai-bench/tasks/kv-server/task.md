# kv-server

Write an HTTP server that keeps text values under keys, in memory. It is started as `main <port>`, listens on `127.0.0.1` at that port, and answers requests until it is stopped. If there is not exactly one argument, or it is not a port number from 1 to 65535 (digits only), print `error: usage: main <port>` and exit with code 2. Everything the program prints, error messages included, goes to standard output.

Each key has a value and a version: 1 when the key is created, plus 1 at each change.

## Requests

The path is matched as sent, without the query (the part from `?` on).

`/kv/<key>`: the key is 1 to 64 characters, each a letter `A-Z` `a-z`, a digit, `.`, `_` or `-`. Any other key (including an empty one or one with `%`) gets `400` `bad key`, whatever the method. Then:

- `GET`: `200` with the value as the body and the header `ETag: "<version>"` (the version in double quotes). A key with no value gets `404` `not found`.
- `PUT`: the body is the new value (it may be empty). A body of more than 1000 bytes gets `413` `too large` and changes nothing. A new key gets `201` `created`; a key that has a value gets `200` `updated`. Both have the header `ETag` with the new version. No other answer has an `ETag`.
- `DELETE`: `204` with no body, or `404` `not found` when the key has no value. A deleted key that is created again starts at version 1.
- If a `PUT` or `DELETE` has an `If-Match` header, it must be exactly the key's current `ETag` (such as `"3"`); otherwise (also when the key has no value) the request gets `412` `version mismatch` and changes nothing. The size check comes before this one.
- Any other method gets `405` `method not allowed` with the header `Allow: GET, PUT, DELETE`.

`/kv`: `GET` lists the keys that have values, sorted by their bytes, one line `<key> <version> <bytes>` each (`<bytes>`: the value's length in UTF-8 bytes), every line ending with a line feed; no keys is an empty body. The query may have `prefix=<text>` (only keys that start with it; `%XX` and `+` are decoded) and `limit=<n>` (at most the first `n` keys, `n` from 1 to 1000 in digits; anything else gets `400` `bad limit`). Other query names are ignored. Any other method gets `405` `method not allowed` with `Allow: GET`.

`/stats`: `GET` gets `200` with the header `Content-Type: application/json` and the body `{"keys":<n>,"bytes":<b>,"writes":<w>}`, with no spaces: the number of keys with values, the total UTF-8 bytes of their values, and the number of `PUT` and `DELETE` requests that changed something. Any other method gets `405` with `Allow: GET`.

Any other path gets `404` `not found`.

The bodies above are exact, with no line feed at the end unless one is shown. The tests check the status, the body, and the headers `ETag`, `Allow` and `Content-Type` (the last one only for `/stats`).

## Example

```
PUT /kv/color   body "blue"          -> 201 created     ETag: "1"
PUT /kv/color   body "green"         -> 200 updated     ETag: "2"
GET /kv/color                        -> 200 green       ETag: "2"
PUT /kv/color   If-Match: "1"        -> 412 version mismatch
GET /kv?prefix=co                    -> 200 "color 2 5\n"
DELETE /kv/color                     -> 204
GET /stats                           -> 200 {"keys":0,"bytes":0,"writes":3}
```
