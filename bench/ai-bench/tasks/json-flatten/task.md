# json-flatten

Write a command-line program that turns a JSON document into one line per value and back. It is started as `main flatten` or `main unflatten` and reads standard input (UTF-8). With any other arguments, print `error: usage: main flatten|unflatten` and exit with code 2. Everything the program prints, error messages included, goes to standard output.

## Paths

A path names a place in the document, from the top: an object key is written as the key, an array item as `[<index>]` (from 0), and a key that follows something else gets a `.` before it. For example, in `{"a": [{"b": 1}]}` the `1` is at `a[0].b`, and in `[[5]]` the `5` is at `[0][0]`.

In a key, `\`, `.`, `[`, `]` and `=` are written with a `\` before them: the key `x.y=z` is written `x\.y\=z`. Every other character is written as it is (keys may be empty).

## Values

A value is written as compact JSON: `true`, `false`, `null`, a number, `{}` or `[]` for an empty object or array, or a string in double quotes in which `"` is written `\"`, `\` is `\\`, a backspace `\b`, a form feed `\f`, a line feed `\n`, a carriage return `\r`, a tab `\t`, any other character below U+0020 as `\u00` and two lowercase hex digits, and every other character as it is.

Numbers in the input are always whole numbers from −1000000000 to 1000000000.

## flatten

The input is one JSON document whose top level is an object or an array; otherwise print `error: bad input` and exit with code 1. Print one line `<path>=<value>` for each value that is not a non-empty object or array, in the order of the document (keys in the order they are written). An empty object or array at the top prints nothing.

## unflatten

Each line is `<path>=<value>`, split at the first `=` that is not escaped. Blank lines are skipped and a trailing `\r` is removed. Nothing else is trimmed.

- A path is a sequence of keys and indexes as above, starting with either. An index is `0` or digits with no leading zero, in `[` `]`. A key may be empty and may contain any character except unescaped `\`, `.`, `[`, `]` and `=`; a `\` must be followed by one of those five. A key at the start has no `.` before it; any other key has one. So an empty path is one empty key, and `a.[0]` is the key `a`, the key `` (empty), then index 0.
- A value is JSON as above, but the input may also use the other JSON string escapes (`\/`, `\b`, `\f`, `\uXXXX`). A number has no sign other than `-`, no leading zeros, no fraction or exponent, and is within the range. No spaces around the value.

Build the document by placing each value at its path. The top level is an object if the first line's path starts with a key, an array if it starts with an index. A line conflicts if its path goes through or ends at a place that already holds a value of another kind (an object where an array is needed, a value where an object is needed, any value twice). A `{}` or `[]` given on a line is a value like any other: a later line whose path goes inside it conflicts. An array grows one item at a time: an index must be an item that already exists or the next one (its length).

Print the document as compact JSON (written as above, keys in the order they first appear) followed by a line feed. With no lines, print `{}`.

Errors, for the first line with a problem (lines counted from 1, blank lines included): `error: line <n>: bad path` (also for a line with no unescaped `=`), `error: line <n>: bad value`, `error: line <n>: conflict`, `error: line <n>: index out of order`. Print only that and exit with code 1.

## Example

`main flatten` with input `{"name": "Ana", "tags": ["a", "b.c"], "x.y": {"": null, "e": {}}}` prints

```
name="Ana"
tags[0]="a"
tags[1]="b.c"
x\.y.=null
x\.y.e={}
```

and `main unflatten` with those lines prints `{"name":"Ana","tags":["a","b.c"],"x.y":{"":null,"e":{}}}`.
