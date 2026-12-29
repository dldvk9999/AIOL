# contacts

Build a small contacts app with several screens.

It starts with three contacts:

| id | name | email |
|---|---|---|
| 1 | Grace Hopper | grace@example.com |
| 2 | Ada Lovelace | ada@example.com |
| 3 | Alan Turing | alan@example.com |

Everything lives in the page: reloading it starts again from these three.

Each screen has its own address, the part after `#` (below). Opening an address shows its
screen, opening a screen changes the address, and the browser's back button goes to the screen
before.

**List** (`#/`, and the start when the address has no `#` part):

- A text field with the placeholder `Search` and a button `New contact`.
- One button per contact, labelled with the contact's name, sorted by name ignoring upper and
  lower case (the lower id first when two names are the same). Clicking it opens that contact.
- Only contacts whose name or email contains the search text (trimmed), ignoring case, are
  shown. Below them, the text `N contacts` (`1 contact` when N is 1) counting the shown ones.
- When none match, the text `No contacts match "<search>"` (the trimmed search text) shows
  in place of the buttons and the count. When there are no contacts at all, the text
  `No contacts yet` shows in their place instead, whatever the search.
- The search text stays while the page is open: going to another screen and back keeps it.
- Right after a contact is deleted, the list shows the text `Deleted <name>` above the search
  field. It goes away when another screen opens.

**Contact** (`#/contact/<id>`): the contact's name as a text, then its email as a text, then
the buttons `Edit` (opens `#/edit/<id>`), `Delete` (removes the contact and opens the list)
and `Back` (opens the list).

**Edit** (`#/edit/<id>`) and **New** (`#/new`, from `New contact`): text fields with the
placeholders `Name` and `Email` (holding the contact's name and email on Edit, empty on New)
and the buttons `Save` and `Cancel`.

- `Save`, or Enter in either field, trims both texts and checks them in this order. The first
  check that fails shows its message as a text under the fields and changes nothing else:
  1. the name is empty: `Name is required`
  2. the email is not valid: `Enter a valid email`. Valid means exactly one `@`, at least one
     character before it, no spaces, and after it a domain with a `.` that is neither its first
     nor its last character (`a@b.co` is valid; `a@b`, `a@.b`, `a@b.`, `@b.co`, `a@@b.co` and
     `a b@c.de` are not).
  3. another contact already has this email, ignoring case: `Email already used`
- When the checks pass, Edit saves the contact and opens `#/contact/<id>`. New adds a contact
  whose id is one more than the highest id used so far (deleted ones count: after deleting 3,
  the next new contact gets 4), then opens its `#/contact/<id>`.
- `Cancel` changes nothing and opens `#/contact/<id>` from Edit, or the list from New.

**Not found**: any other address, and `#/contact/<id>` or `#/edit/<id>` for an id that no
contact has, shows the text `Not found` and a button `Back to contacts` that opens the list.

Names and emails are shown exactly as saved (after trimming), whatever characters they contain.

The hidden tests use the page in a 480×720 window. They open an address, type into the fields
(found by placeholder), click buttons by their label, press Enter and the back button, then
compare the texts and button labels the page shows, in order, exactly.
