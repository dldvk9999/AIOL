# static-server

Write an HTTP server for the files in the folder `public` of the current directory. It is started as `main <port>`, listens on `127.0.0.1` at that port, and answers requests until it is stopped. `<port>` is a port number from 1 to 65535 (digits only). With anything else (or another number of arguments), print `error: usage: main <port>` and exit with code 2. Everything the program prints, error messages included, goes to standard output.

The server only reads files and never changes anything. Each request reads the files again.

## Requests

Only `GET` is served: any other method gets `405` `method not allowed` with the header `Allow: GET`.

The path is taken as sent, without the query (the part from `?` on). It is percent-decoded once: `%20` is a space, `%2F` is `/`, `%C3%A9` is `é` (the bytes are UTF-8); a `%` that is not followed by two hex digits stays as it is, and so does `+`. Then:

- A decoded path that has a `..` part (`/../x`, `/a/../b`, `/a/..`) gets `404` `not found`, even if it would stay inside `public`.
- Otherwise the path names `public/<path>`. A path that ends with `/` names the file `index.html` in that folder: `/` is `public/index.html` and `/docs/` is `public/docs/index.html`.
- If that is a file, the answer is `200` with the file's content as the body.
- Anything else gets `404` `not found`: a missing file, a folder named without the final `/`, a folder without `index.html`, and every path that would read something outside `public`, such as through a symbolic link inside `public` that points outside it (directly or through other links), or a path with a NUL character (`%00`). A symbolic link inside `public` that leads to a file or folder inside `public` is followed.

The bodies are exact: `not found` and `method not allowed` have no line feed at the end. The tests check the status, the body and the header `Allow`.

## Example

With `public/index.html` holding `<h1>Hi</h1>` and `public/docs/a b.txt` holding `notes`, started as `main 8080`:

```
GET /                  -> 200 <h1>Hi</h1>
GET /docs/a%20b.txt    -> 200 notes
GET /docs              -> 404 not found
GET /../secret.txt     -> 404 not found
POST /                 -> 405 method not allowed   Allow: GET
```
