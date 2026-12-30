# dir-report

Write a command-line program that summarizes the files under a directory. It is started as `main <dir>` or `main <dir> --top <n>`, where `<n>` is a whole number from 1 to 100 in digits (3 when not given). With other arguments, print `error: usage: main <dir> [--top <n>]` and exit with code 2. Everything the program prints, error messages included, goes to standard output.

If nothing exists at `<dir>`, print `error: not found: <dir>`; if it is not a directory, print `error: not a directory: <dir>`. Both exit with code 1.

Look at everything under `<dir>`, at any depth. A symbolic link is counted as a link and nothing more: it is not followed, even when it points to a directory, and it is not a file. Every other directory is entered.

Print, in this order:

```
files <number of files>
dirs <number of directories under <dir>, not counting <dir> itself>
links <number of symbolic links>
bytes <total size of the files in bytes>
largest
  <size> <path>
extensions
  <extension> <number of files> <total size>
```

- Under `largest`, the `<n>` largest files (all of them if there are fewer), largest first; files of the same size are ordered by path. A path is relative to `<dir>`, with `/` between names (`docs/notes.txt`).
- Under `extensions`, one line for each extension of the files, the largest total size first; equal totals are ordered by extension. The extension of a file is what follows the last `.` in its name, with ASCII letters made lower case (`photo.JPG` is `jpg`, `a.tar.gz` is `gz`). A name with no `.`, or whose only `.` is its first character or whose last character is the `.` (`README`, `.bashrc`, `notes.`), has the extension `(none)`.
- "Ordered by" means by the UTF-8 bytes of the text. Sizes are in bytes.

## Example

For a directory `site` that holds `index.html` (120 bytes), `img/logo.PNG` (2048 bytes), `img/icon.png` (300 bytes), `.env` (10 bytes), an empty directory `drafts`, and a symbolic link `img/old` that points to `../drafts`, `main site --top 2` prints:

```
files 4
dirs 2
links 1
bytes 2478
largest
  2048 img/logo.PNG
  300 img/icon.png
extensions
  png 2 2348
  html 1 120
  (none) 1 10
```
