# md-lite

Write a command-line program that turns a small subset of Markdown into HTML. It reads standard input (UTF-8) and writes HTML to standard output. It takes no arguments: with any, print `error: usage: main < input.md` and exit with code 2. Everything the program prints, error messages included, goes to standard output.

The output goes into a web page that shows text written by anyone, so no text from the input may become HTML markup except as described here.

## Blocks

Split the input into lines (a trailing `\r` is removed) and trim spaces and tabs at both ends of each line. Then, from the top:

- An empty line ends the current paragraph or list.
- A line that starts with 1 to 3 `#` and then a space is a heading: `<h1>`, `<h2>` or `<h3>` (by the number of `#`) around the inline text of the rest of the line, trimmed.
- A line that starts with `- ` is a list item. Consecutive list items form one list: a line `<ul>`, then one line `<li>…</li>` per item with the inline text of the rest of the line (trimmed), then a line `</ul>`.
- Any other line is paragraph text. Consecutive paragraph lines are joined with one space, and the paragraph is written as one line `<p>…</p>` around the inline text.

A heading or a list item also ends a paragraph, and a non-list line ends a list. Each heading and paragraph is one output line. Empty input prints nothing.

## Inline text

Read the text from left to right. At each position, the first rule that applies:

1. `\` followed by one of `` \ ` * [ ] ( ) `` is that character as plain text.
2. `` ` `` starts code if there is another `` ` `` later: `<code>` around the text between them, then continue after the closing one. Otherwise the `` ` `` is plain text.
3. `**` starts bold if there is another `**` later with at least one character between: `<strong>` around the text between them, then continue after the closing `**`. Otherwise both `*` are plain text.
4. `*` starts emphasis if there is another `*` later with at least one character between: `<em>` around the text between them. Otherwise the `*` is plain text.
5. `[` starts a link when it is followed by a text with no `]`, then `](`, then an address with no spaces, tabs or `)`, then `)`. The address is safe when it starts with `http://`, `https://`, `#`, or `/` not followed by another `/`. A safe address gives `<a href="ADDRESS">TEXT</a>`; any other address gives only the text. Then continue after the `)`. If the `[` does not start a link, it is plain text.
6. Any other character is plain text.

The text inside code, bold, emphasis and links is taken as it is: no rules apply inside, not even rule 1 (bold looks for the next `**`, emphasis for the next `*`, a link for the first `]`).

All text that goes into the output, plain or inside an element or an `href`, is escaped: `&` as `&amp;`, `<` as `&lt;`, `>` as `&gt;`, `"` as `&quot;` and `'` as `&#39;`.

## Example

Input:

```
# Notes & *ideas*

Use `<b>` tags **only** here,
see [the guide](https://example.com/a?x=1&y=2).
- one
- two [bad](javascript:alert(1))
```

Output:

```
<h1>Notes &amp; <em>ideas</em></h1>
<p>Use <code>&lt;b&gt;</code> tags <strong>only</strong> here, see <a href="https://example.com/a?x=1&amp;y=2">the guide</a>.</p>
<ul>
<li>one</li>
<li>two bad)</li>
</ul>
```

In the last item the address ends at the first `)`: `javascript:alert(1` is not safe, so only `bad` is written, and the second `)` is plain text.
