# image-info

Write a program that reports the format and the size of image files. It is run as `main <file>...` with one or more paths. With no arguments, print `error: usage: main <file>...` and exit with code 2. Everything the program prints goes to standard output.

For each file, in the order given, print one line that starts with the path as given:

- `<path>: <format> <width>x<height>` for a PNG, GIF, BMP or JPEG image, with the format in lower case: `png`, `gif`, `bmp` or `jpeg`;
- `<path>: unknown format` when the file does not begin with one of the signatures below (an empty file too);
- `<path>: truncated` when it begins with a signature but ends before the width and the height;
- `<path>: corrupt` when it begins with a signature but the bytes after it break the rules below;
- `<path>: cannot read` when it cannot be read as a file (missing, or a folder).

The exit code is 0 when every file got a size, and 1 otherwise.

## Formats

The format comes from the first bytes, never from the file name. Byte positions count from 0; "big-endian" means the most significant byte comes first and "little-endian" means it comes last. All numbers are unsigned unless the rule says otherwise.

- **PNG**: the signature is the 8 bytes `89 50 4E 47 0D 0A 1A 0A`. A PNG shorter than 24 bytes is truncated. Bytes 12 to 15 must be `IHDR` (`49 48 44 52`), else the file is corrupt. The width is the 4-byte big-endian number at bytes 16 to 19, and the height the one at 20 to 23.
- **GIF**: the signature is the 6 bytes `GIF87a` or `GIF89a`. A GIF shorter than 10 bytes is truncated. The width is the 2-byte little-endian number at bytes 6 and 7, and the height the one at 8 and 9.
- **BMP**: the signature is the 2 bytes `BM`. The 4-byte little-endian number at bytes 14 to 17 is the header size. When it is 12, the width and the height are 2-byte little-endian numbers at bytes 18 to 19 and 20 to 21 (the file needs 22 bytes). Otherwise they are 4-byte little-endian **signed** numbers (two's complement) at bytes 18 to 21 and 22 to 25 (the file needs 26 bytes); a negative height (an image stored top-down) is printed without its sign. A negative width makes the file corrupt. A BMP shorter than it needs is truncated.
- **JPEG**: the signature is the 2 bytes `FF D8`. After it come segments, one after another. A segment starts with the byte `FF` and then a marker byte; more `FF` bytes may come before the marker byte, and they are skipped. A position where a segment should start but whose byte is not `FF` makes the file corrupt.
  - The markers `01` and `D0` to `D7` stand alone: the next segment starts right after the marker byte.
  - The markers `D9` (end of image) and `DA` (start of scan) before a frame header make the file corrupt.
  - Every other marker is followed by a 2-byte big-endian length that counts itself and the segment's data but not the `FF` and the marker: the next segment starts `length` bytes after the first length byte. A length below 2 makes the file corrupt.
  - A frame header is a segment whose marker is `C0` to `CF` except `C4`, `C8` and `CC`. Its data (after the length) is one byte of precision, then the height as a 2-byte big-endian number, then the width as a 2-byte big-endian number. The first frame header gives the size.

A JPEG is truncated when it ends where these rules need another byte, before a frame header's width. A file that is shorter than a whole signature, such as the 3 bytes `89 50 4E`, does not begin with that signature.

## Example

```
$ main logo.png anim.gif notes.txt missing.jpg
logo.png: png 640x480
anim.gif: gif 16x16
notes.txt: unknown format
missing.jpg: cannot read
```

The exit code is 1, since two files got no size.
