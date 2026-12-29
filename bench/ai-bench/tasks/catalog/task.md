# catalog

Build a product catalog page that loads its data from JSON files next to the page.

**Loading the list.** When the list screen opens, the page fetches `products.json` (a relative
address, from the same folder as the page). While it loads, it shows the text
`Loading products…`. The file holds a JSON array of products:

```json
[{"id": 1, "name": "Kettle", "price_cents": 2450, "stock": 3}]
```

`id` is a whole number, unique; `name` a string; `price_cents` and `stock` whole numbers, 0 or
more. Other fields may be present and are ignored.

If the answer's status is not 200, the page shows the text `Could not load products (HTTP <status>)`
(`Could not load products` when the request itself fails) and a button `Retry` that fetches
again. If the status is 200 but the body is not such an array (not JSON, a missing field, a
field of the wrong type), it shows `Could not load products (bad data)` and `Retry`.

**The list screen** (address `#/`, and the start when the address has no `#` part). Once loaded:

- A text field with the placeholder `Search` and two buttons, `By name` and `By price`.
- Below them a text: `N products` (`1 product` when N is 1), where N counts every product that
  matches the search, also those that `Show more` has not shown yet; or,
  when the file holds no products at all, `No products yet`; or, when there are products but
  none match the search, `No products match "<search>"` (the trimmed search text).
- Then one row per product shown: a button labelled with the product's name, which opens its
  screen, and after it a text with its price and stock: `$24.50 · 3 in stock`, or
  `$24.50 · sold out` when the stock is 0. Prices are dollars with two decimals and a comma
  between thousands: `$0.05`, `$7.00`, `$1,234.50`, `$12,000.00`.
- The search keeps the products whose name contains the trimmed search text, ignoring case.
- Sorting: `By name` (the start) sorts by name ignoring case, then by id. `By price` sorts by
  price, lowest first, then by name ignoring case, then by id.
- Only the first 5 products show at first. While more are left, a button `Show more` below the
  rows shows 5 more. Typing in the search or clicking a sort button goes back to showing 5.
- The search, the sort and the number shown stay when the list is left and opened again.

**The product screen** (address `#/product/<id>`). It fetches `product-<id>.json` from the same
folder, showing `Loading product…` meanwhile. That file holds one object with the fields above
and `description` (a string). The screen shows, as texts in this order, the name, the price and
stock text as on the list (`$24.50 · 3 in stock`), and the description, then a button `Back`
that opens the list. If the fetch fails it shows `Could not load product (HTTP <status>)`
(`Could not load product` when the request itself fails) or `Could not load product (bad data)`,
and the `Back` button.

Any other address shows the list. The browser's back button goes to the screen before.

Names and descriptions are shown exactly as they are in the files, whatever characters they
contain.

The workspace has sample files in `samples/`. Put them where the page can fetch them while you
work: the hidden tests use their own files, placed next to the built page.

The hidden tests use the page in a 480×720 window. They open an address, type into the field,
click buttons by their label and press the back button, then compare the texts and button
labels the page shows, in order, exactly, once the page has nothing left to load.
