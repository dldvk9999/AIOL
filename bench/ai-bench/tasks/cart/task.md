# cart

Build a one-page shopping list app.

The page has a text field with the placeholder `Item`, a text field with the placeholder `Qty`
and a button `Add`.

**Adding** (clicking `Add`, or pressing Enter in either field):

1. The item name is the `Item` field's text with spaces trimmed from both ends. If it is empty,
   show the message `Enter an item name` and change nothing else.
2. The quantity is the `Qty` field's text, trimmed. Empty means 1. Otherwise it must be a whole
   number from 1 to 99 written with digits only (`7` and `12` are fine; `+3`, `1.5`, `0`, `100`
   and `two` are not). If it is not, show the message `Quantity must be 1 to 99` and change
   nothing else.
3. If an item with the same name, ignoring upper and lower case, is already on the list, add the
   quantity to it and keep the name as first written. If that would make it more than 99, show
   `Quantity must be 1 to 99` and change nothing else. Otherwise the item goes at the end of the
   list.
4. After a successful add, both fields are empty and no message is shown.

At most one message shows at a time. Only adding changes it: a failed add replaces it, a
successful add removes it.

**The list.** Each item is one row, in the order the items were added, with the text
`<name> × <qty>` as one piece of text (`×` is U+00D7 with a space on each side, as in
`milk × 2`) and three buttons: `+`, `-` and `Remove`.

- `+` adds 1 to the item's quantity, but never above 99 (at 99 it does nothing).
- `-` takes 1 away; at quantity 1 it removes the item.
- `Remove` removes the item.

Below the rows, the text `Total: N items`, where N is the sum of all quantities
(`Total: 1 item` when N is 1), and a button `Clear` that removes every item.

When the list is empty, the page shows the text `Your list is empty` in place of the rows, the
total and the `Clear` button.

Item names are shown exactly as typed (after trimming), whatever characters they contain.

The hidden tests use the page in a 480×720 window: they type into the fields (found by
placeholder), click buttons by their label (the second `+` is the `+` of the second row) and
press Enter, then compare the texts the page shows, in order, exactly.
