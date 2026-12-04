# table-format

Write a command-line program that prints tab-separated values from standard input as an aligned text table.

- Every non-empty line is a row (a trailing carriage return is removed first); its cells are separated by tab characters. The first row is the header. Rows may have fewer cells than others: missing cells are empty.
- A column's width is the largest number of characters (Unicode code points) among its cells, header included.
- A column is numeric if it has at least one non-empty cell below the header and every non-empty cell below the header is a number: an optional `-`, digits, and optionally `.` followed by digits. Numeric columns are right-aligned and the others left-aligned; the header cell follows its column.
- Print the header row, a separator row, then the other rows in input order. A row's cells are padded with spaces to their column's width and joined with ` | `; spaces at the end of a printed line are removed. The separator row is each column's width in `-` characters, joined with `-+-`.
- Empty input prints nothing.

Example input (tabs between the cells):

```
name	qty	note
apple	3	red
kiwi	12
```

Output:

```
name  | qty | note
------+-----+-----
apple |   3 | red
kiwi  |  12 |
```
