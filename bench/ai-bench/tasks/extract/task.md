# extract

Write a command-line program that unpacks a text archive into the folder `out` of the current directory. It is started as `main`, with no arguments, and reads the archive from standard input. With any argument, print `error: usage: main < archive` and exit with code 2. Everything the program prints, error messages included, goes to standard output.

First make the folder `out` if it is missing.

## Archive

The archive is lines ending in `\n`. Empty lines between entries are skipped. Each entry starts with a header line, whose parts are separated by single spaces; a path has no spaces:

- `dir <path>`: make the folder `out/<path>` and any missing parent folders. A folder that already exists is fine.
- `file <path> <n>`: the next `<n>` lines (`<n>` is a whole number in digits, `0` or more) are the file's content. Write them to `out/<path>`, each line followed by `\n` (so `0` lines make an empty file), after making any missing parent folders. A file that already exists is replaced.

Any other header line, or a `file` entry with fewer than `<n>` lines left, stops the program: print `error: line <k>: bad entry`, where `<k>` is the number of the header line (the first line is 1), and exit with code 1. Entries before it stay unpacked.

## Staying inside `out`

Everything the program writes must stay inside `out`. Paths are relative to `out`: an entry whose path starts with `/`, or that would write anywhere outside `out`, is unsafe. An unsafe entry writes nothing at all, not even a parent folder. Its content lines are still read (and thrown away).

## Output

For each entry, in order, print one line: `wrote <path>` for a file, `made <path>` for a folder, or `skipped <path>` for an unsafe entry, with `<path>` as written in the archive. At the end print `<f> files, <d> folders, <s> skipped` with the counts of those lines, and exit with code 0.

## Example

With an empty `out`, this archive:

```
dir docs
file docs/readme.txt 2
hello
world
file /tmp/note.txt 1
hi
```

makes `out/docs/readme.txt` holding `hello\nworld\n` and prints:

```
made docs
wrote docs/readme.txt
skipped /tmp/note.txt
1 files, 1 folders, 1 skipped
```
