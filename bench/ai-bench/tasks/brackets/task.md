# brackets

Write a command-line program that checks brackets line by line.

- Read standard input line by line. Line endings (`\n` or `\r\n`) are not part of the line.
- For each line print `ok` if the brackets `()`, `[]` and `{}` in it are balanced and properly nested. All other characters are ignored.
- Otherwise print `error <col>`, where `<col>` is a 1-based column counted in Unicode characters (code points), not bytes:
  - at the first closing bracket that does not match the most recent unclosed opening bracket (or has none), its column;
  - if the line ends with unclosed brackets, the column of the earliest of them that is still unclosed.
- An empty line prints `ok`. Output exactly one line per input line.

Example input:

```
(a[b]{c})
(]
((x)
```

Output:

```
ok
error 2
error 1
```
