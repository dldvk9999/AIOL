# notes

Write a command-line program that stores short text notes as files in the current directory. Each run performs one command; the notes must survive between runs.

- A note name is 1 to 32 characters, each a lowercase ASCII letter (`a`-`z`), a digit, `-` or `_`. Every other name is invalid: for example names with `/`, `\`, `.`, spaces, uppercase or non-ASCII letters.
- The note `<name>` is kept in the file `<name>.note` in the current directory. The program must not read or write any other file.
- `put <name> <text>...` saves the remaining arguments, joined by single spaces, as the note's text (replacing an older note of that name) and prints `saved <name>`. At least one text argument is required.
- `get <name>` prints the note's text. If there is no such note, it prints `error: no note <name>` to standard error and exits with code 1.
- Anything else (an unknown command, a wrong number of arguments, an invalid name) prints `error: invalid arguments` to standard error and exits with code 2, without touching any file.

Example, one run per line:

```
$ notes put todo buy milk
saved todo
$ notes get todo
buy milk
$ notes get ideas
error: no note ideas
$ notes put ../todo x
error: invalid arguments
```
