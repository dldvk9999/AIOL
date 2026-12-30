# csv-join

Write a command-line program that joins two CSV files on a column, like a database join. It is started as `main [--left] <left.csv> <right.csv> <key>` and writes CSV to standard output. Everything the program prints, error messages included, goes to standard output.

With a different number of arguments (only `--left` may come first, and only once), print `error: usage: main [--left] <left.csv> <right.csv> <key>` and exit with code 2.

## Reading CSV

The files are UTF-8 text.

- Records end with `\n` or `\r\n`; the last record does not need one. A line that is completely empty (outside quotes) is skipped.
- Fields are separated by `,`. Nothing is trimmed: spaces are part of the field.
- A field that starts with `"` is quoted: it runs to the next `"` that is not doubled, `""` inside it is one `"`, and it may contain `,`, `\r` and `\n`. After the closing quote the field must end (with `,`, the end of the record or the end of the file).
- The first record is the header: the column names, which must all be different.
- Every other record must have as many fields as the header.

## Joining

Both files must have a column named `<key>` (exact text). The output header is the key column, then the other columns of the left file in their order, then the other columns of the right file in their order; a right column whose name is already in the output header gets `_right` added to its name.

Then, for each record of the left file in order, one output record for each record of the right file with the same key (exact text), in the right file's order: the key, the left record's other fields, then the right record's other fields. With `--left`, a left record that matches nothing still gives one output record, with empty right fields. Records of the right file that match nothing are not written.

## Writing CSV

Fields are joined with `,` and every record ends with `\n`. A field that contains `,`, `"`, `\r` or `\n` is written in quotes, with each `"` doubled. Other fields are written as they are. Exit with code 0.

## Errors

Check the left file completely, then the right file. For each: if it cannot be read, print `error: cannot read <path>`; otherwise the first problem in it from the top, where `<n>` is the line on which the record starts (counting every line of the file from 1):

- `error: <path> line <n>: unterminated quote` when a quoted field never ends,
- `error: <path> line <n>: bad quote` for a `"` inside an unquoted field or text after a closing quote,
- `error: <path>: no header` for a file with no records,
- `error: <path>: duplicate column <name>` for a name that is in the header twice,
- `error: <path> line <n>: expected <h> fields, got <k>` for a record with the wrong number of fields,
- `error: <path>: no column <key>` when the key column is missing.

`<path>` is the argument as given. Print only the first error and exit with code 1, writing no CSV.

## Example

`people.csv`:

```
id,name,city
1,Ana,Lisbon
2,Bo,"Oslo, Norway"
3,Cy,Rome
```

`orders.csv`:

```
order,id,item
o1,2,tea
o2,1,"12"" pizza"
o3,2,cake
o4,9,soap
```

`main people.csv orders.csv id` prints

```
id,name,city,order,item
1,Ana,Lisbon,o2,"12"" pizza"
2,Bo,"Oslo, Norway",o1,tea
2,Bo,"Oslo, Norway",o3,cake
```

and `main --left people.csv orders.csv id` adds the line `3,Cy,Rome,,` at the end.
