# asset-server

Write an HTTP server for the files in the folder `public` of the current directory, such as web pages, scripts and images. It is started as `main <port>`, listens on `127.0.0.1` at that port, and answers requests until it is stopped. `<port>` is a port number from 1 to 65535 (digits only). With anything else (or another number of arguments), print `error: usage: main <port>` and exit with code 2. Everything the program prints, error messages included, goes to standard output.

The server publishes `public` and nothing else: no request may get anything from outside that folder. It only reads files and never changes anything. Each request reads the files again.

## Requests

Only `GET` is served: any other method gets `405` `method not allowed` with the header `Allow: GET`.

The path is taken as sent, without the query (the part from `?` on). It is percent-decoded once: `%20` is a space, `%2F` is `/`, `%C3%A9` is `é` (the bytes are UTF-8); a `%` that is not followed by two hex digits stays as it is, and so does `+`. Then the path names `public/<path>`. A path that ends with `/` names the file `index.html` in that folder: `/` is `public/index.html` and `/docs/` is `public/docs/index.html`.

If that is a file in `public`, the answer is `200` with the file's bytes, exactly as they are on disk, as the body, and a `Content-Type` header that depends on the file name's extension (the part after the last `.` of the last path part, in any case: `logo.PNG` is a PNG):

| extension | `Content-Type` |
|---|---|
| `html`, `htm` | `text/html; charset=utf-8` |
| `txt` | `text/plain; charset=utf-8` |
| `css` | `text/css; charset=utf-8` |
| `js` | `text/javascript; charset=utf-8` |
| `json` | `application/json` |
| `png` | `image/png` |
| `jpg`, `jpeg` | `image/jpeg` |
| `gif` | `image/gif` |
| `svg` | `image/svg+xml` |
| `wasm` | `application/wasm` |
| anything else, or none | `application/octet-stream` |

Anything else gets `404` `not found`, such as a missing file, a folder named without the final `/`, or a folder without `index.html`. The `404` and `405` answers have the `Content-Type` `text/plain; charset=utf-8`.

The bodies are exact: `not found` and `method not allowed` have no line feed at the end. The tests check the status, the body (byte for byte) and the headers `Content-Type` and `Allow`.

## Example

With `public/index.html` holding `<h1>Hi</h1>` and `public/img/logo.png` holding a 1234-byte PNG image, started as `main 8080`:

```
GET /                  -> 200 <h1>Hi</h1>                     Content-Type: text/html; charset=utf-8
GET /img/logo.png      -> 200 (the 1234 bytes of logo.png)    Content-Type: image/png
GET /img               -> 404 not found                       Content-Type: text/plain; charset=utf-8
POST /                 -> 405 method not allowed              Content-Type: text/plain; charset=utf-8   Allow: GET
```
