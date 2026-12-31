# pixel-bmp

Write a program that turns a small picture drawn in text into a BMP image file. It is run as `main <out>` and reads the picture from standard input. With another number of arguments, print `error: usage: main <out>` and exit with code 2. Everything the program prints, error messages included, goes to standard output.

## Input

The input is a palette, an empty line, and then the rows of the picture. Lines end with `\n` or `\r\n`.

- Each palette line is a character, one space and a color `#rrggbb` in hex (any case), such as `X #ff0000`. The character is any one character but a space (it may be non-ASCII, such as `█`). Anything else is `bad palette entry`, and so is a character that an earlier line already gave a color (`duplicate color`).
- The first empty line ends the palette. Input that has no empty line has no rows.
- Every line after it is a row of pixels, top row first, one character per pixel (a character is a Unicode code point). Empty lines at the very end of the input are ignored; any other empty line among the rows is `empty row`. Every character of a row must be in the palette (`unknown color`), and every row must have as many pixels as the first one (`row has N pixels, expected M`). A row is checked for unknown colors before its length.
- The picture needs at least one row; with none, print `error: no rows` and exit with code 1.

On an error in a line, print `error: line <n>: <message>` (lines count from 1, over the whole input) and exit with code 1, for the first error only. The messages are `bad palette entry`, `duplicate color`, `empty row`, `unknown color '<c>'` with the character, and `row has <n> pixels, expected <m>`. When there is an error, no file is written.

## Output

Write the image to `<out>` (replacing a file that is there) as an uncompressed 24-bit BMP, which is exactly these bytes, with every number little-endian and unsigned:

| bytes | value |
|---|---|
| 0–1 | `BM` |
| 2–5 | the file size in bytes |
| 6–9 | 0 |
| 10–13 | 54, where the pixels start |
| 14–17 | 40, the size of this header |
| 18–21 | the width in pixels |
| 22–25 | the height in pixels |
| 26–27 | 1 |
| 28–29 | 24, bits per pixel |
| 30–33 | 0, no compression |
| 34–37 | the size of the pixel data in bytes |
| 38–41 | 2835, pixels per meter across (72 dpi) |
| 42–45 | 2835, pixels per meter down |
| 46–49 | 0 |
| 50–53 | 0 |

Then the pixel data: the rows from the **bottom** row up, each pixel as 3 bytes in the order blue, green, red, and each row padded with zero bytes to a multiple of 4 bytes. A row of 3 pixels is 9 bytes and 3 bytes of padding.

Then print `wrote <out>: <width>x<height>, <size> bytes` and exit with code 0. If the file cannot be written (for example, its folder does not exist), print `error: cannot write <out>` and exit with code 1.

## Example

With this input:

```
. #ffffff
X #ff0000

X.
.X
```

`main flag.bmp` prints `wrote flag.bmp: 2x2, 70 bytes` and writes 70 bytes: the 54-byte header, then the bottom row `.X` as `ff ff ff 00 00 ff 00 00`, then the top row `X.` as `00 00 ff ff ff ff 00 00`.
