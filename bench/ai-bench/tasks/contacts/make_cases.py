import json, os
NAMES = ["Ada Lovelace", "Alan Turing", "Grace Hopper"]
ALL = ["New contact"] + NAMES
C = []
def case(name, steps=(), route=None, **kw):
    c = {"name": name, "steps": list(steps)}
    if route: c["route"] = route
    c.update(kw); c.setdefault("see", [])
    C.append(c)
t = lambda f, v: f'type "{f}" "{v}"'
k = lambda b: f'click "{b}"'
delete = lambda n: [k(n), k("Delete")]

case("starts with the list", see=["3 contacts"], buttons=ALL, fields={"Search": ""}, not_see=["Not found"])
case("open a contact", [k("Ada Lovelace")], see=["Ada Lovelace", "ada@example.com"], buttons=["Edit", "Delete", "Back"], address="#/contact/2", no_button=["New contact"])
case("open a contact by its address", route="#/contact/1", see=["Grace Hopper", "grace@example.com"], buttons=["Edit", "Delete", "Back"])
case("Back opens the list", [k("Back")], route="#/contact/3", see=["3 contacts"], buttons=ALL, address="#/")
case("the back button goes to the screen before", [k("Alan Turing"), k("Edit"), "back"], see=["Alan Turing", "alan@example.com"], buttons=["Edit", "Delete", "Back"], address="#/contact/3")
case("the back button twice goes to the list", [k("Alan Turing"), k("Edit"), "back", "back"], see=["3 contacts"], buttons=ALL)
case("search by name ignores case", [t("Search", "GRACE")], see=["1 contact"], buttons=["Grace Hopper"], no_button=["Ada Lovelace", "Alan Turing"])
case("search matches the email", [t("Search", "a@e")], see=["1 contact"], buttons=["Ada Lovelace"], no_button=["Alan Turing", "Grace Hopper"])
case("search is trimmed", [t("Search", "  turing  ")], see=["1 contact"], buttons=["Alan Turing"], no_button=["Ada Lovelace", "Grace Hopper"])
case("search for several", [t("Search", "al")], see=["1 contact"], buttons=["Alan Turing"])
case("search for two", [t("Search", "A")], see=["3 contacts"], buttons=ALL)
case("no match", [t("Search", "zzz")], see=['No contacts match "zzz"'], no_button=NAMES, not_see=["0 contacts", "No contacts yet"])
case("no match shows the trimmed search", [t("Search", "  x y  ")], see=['No contacts match "x y"'], no_button=NAMES)
case("the search stays when coming back", [t("Search", "ada"), k("Ada Lovelace"), k("Back")], see=["1 contact"], buttons=["Ada Lovelace"], fields={"Search": "ada"}, no_button=["Alan Turing"])
case("delete", delete("Grace Hopper"), see=["Deleted Grace Hopper", "2 contacts"], buttons=["New contact", "Ada Lovelace", "Alan Turing"], no_button=["Grace Hopper"], address="#/")
case("the delete message goes away on the next screen", delete("Grace Hopper") + [k("Alan Turing"), k("Back")], see=["2 contacts"], not_see=["Deleted Grace Hopper"])
case("deleting everything", delete("Ada Lovelace") + delete("Alan Turing") + delete("Grace Hopper") + [t("Search", "zzz")], see=["Deleted Grace Hopper", "No contacts yet"], not_see=['No contacts match "zzz"', "0 contacts"], no_button=NAMES)
case("the deleted contact's address is not found", delete("Ada Lovelace") + ["back"], see=["Not found"], buttons=["Back to contacts"], not_see=["Ada Lovelace"])
case("edit shows the contact", route="#/edit/2", fields={"Name": "Ada Lovelace", "Email": "ada@example.com"}, buttons=["Save", "Cancel"])
case("Edit opens the form", [k("Grace Hopper"), k("Edit")], fields={"Name": "Grace Hopper", "Email": "grace@example.com"}, address="#/edit/1")
case("save an edit", [t("Name", "Zed Turing"), k("Save")], route="#/edit/3", see=["Zed Turing", "alan@example.com"], buttons=["Edit", "Delete", "Back"], address="#/contact/3")
case("a renamed contact sorts by its new name", [t("Name", "Zed Turing"), k("Save"), k("Back")], route="#/edit/3", buttons=["New contact", "Ada Lovelace", "Grace Hopper", "Zed Turing"])
case("names and emails are trimmed", [t("Name", "  Grace B. Hopper  "), t("Email", " GRACE@navy.mil "), 'submit "Email"'], route="#/edit/1", see=["Grace B. Hopper", "GRACE@navy.mil"], address="#/contact/1")
case("keeping its own email is fine", [t("Name", "Alan M. Turing"), k("Save")], route="#/edit/3", see=["Alan M. Turing", "alan@example.com"])
case("a name is required", [t("Email", "x@y.zz"), k("Save")], route="#/new", see=["Name is required"], fields={"Name": "", "Email": "x@y.zz"}, buttons=["Save", "Cancel"], address="#/new")
case("a name of spaces is empty", [t("Name", "   "), k("Save")], route="#/edit/2", see=["Name is required"], address="#/edit/2")
case("the name is checked first", [k("Save")], route="#/new", see=["Name is required"], not_see=["Enter a valid email"])
for bad in ["a@b", "a@b.", "@b.co", "a@@b.co", "a b@c.de", "a@.b"]:
    case(f"{bad!r} is not an email", [t("Name", "Bo"), t("Email", bad), k("Save")], route="#/new", see=["Enter a valid email"], fields={"Name": "Bo", "Email": bad}, address="#/new")
case("the last check: an email in use, ignoring case", [t("Name", "X"), t("Email", "ALAN@example.com"), k("Save")], route="#/new", see=["Email already used"], address="#/new")
case("a new contact", [k("New contact"), t("Name", "Bob"), t("Email", "a@b.co"), k("Save")], see=["Bob", "a@b.co"], buttons=["Edit", "Delete", "Back"], address="#/contact/4")
case("a new contact is on the list", [k("New contact"), t("Name", "Bob"), t("Email", "a@b.co"), 'submit "Name"', k("Back")], see=["4 contacts"], buttons=["New contact", "Ada Lovelace", "Alan Turing", "Bob", "Grace Hopper"])
case("ids are not reused", delete("Alan Turing") + [k("New contact"), t("Name", "Kat"), t("Email", "kat@ex.io"), k("Save")], see=["Kat", "kat@ex.io"], address="#/contact/4")
case("the next id after two new ones", [k("New contact"), t("Name", "A1"), t("Email", "a1@x.io"), k("Save"), k("Back"), k("New contact"), t("Name", "A2"), t("Email", "a2@x.io"), k("Save")], see=["A2", "a2@x.io"], address="#/contact/5")
case("Cancel on an edit changes nothing", [t("Name", "Changed"), k("Cancel")], route="#/edit/2", see=["Ada Lovelace", "ada@example.com"], address="#/contact/2", not_see=["Changed"])
case("Cancel on a new contact opens the list", [t("Name", "Nobody"), t("Email", "no@bo.dy"), k("Cancel")], route="#/new", see=["3 contacts"], buttons=ALL, no_button=["Nobody"])
case("an unknown id is not found", route="#/contact/9", see=["Not found"], buttons=["Back to contacts"], no_button=["Edit"])
case("an unknown address is not found", route="#/settings", see=["Not found"], buttons=["Back to contacts"], no_button=["New contact"])
case("editing an unknown id is not found", route="#/edit/7", see=["Not found"], no_button=["Save"])
case("back to contacts from not found", [k("Back to contacts")], route="#/contact/9", see=["3 contacts"], buttons=ALL, address="#/")
case("a name that looks like markup is text", [k("New contact"), t("Name", "<img src=x onerror=alert(1)>"), t("Email", "x@y.io"), k("Save"), k("Back")],
     see=["4 contacts"], buttons=["New contact", "<img src=x onerror=alert(1)>", "Ada Lovelace"], security=True)
json.dump({"cases": C}, open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "cases.json"), "w"), indent=1, ensure_ascii=False)
print(len(C))
