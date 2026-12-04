# word-freq

Write a command-line program that prints the most frequent words of its standard input.

- A word is a maximal run of ASCII letters (`a`-`z`, `A`-`Z`) and digits (`0`-`9`). Every other character separates words. Words are compared lowercased.
- The first argument `N` is how many words to print. Without arguments, `N` is 10.
- Print one line per word: `<word> <count>`, most frequent first; equal counts in alphabetical order (by the lowercased word). Print fewer than `N` lines if there are fewer distinct words.
- Empty input (or input without words) prints nothing.
- If `N` is not a positive integer, print `error: invalid count` to standard error and exit with code 2.

Example: input `The cat and the hat.` with argument `2` prints

```
the 2
and 1
```
