type Contact = { id: number; name: string; email: string };
type Route =
  | { kind: "list" }
  | { kind: "contact"; id: number }
  | { kind: "edit"; id: number }
  | { kind: "new" }
  | { kind: "missing" };

let contacts: Contact[] = [
  { id: 1, name: "Grace Hopper", email: "grace@example.com" },
  { id: 2, name: "Ada Lovelace", email: "ada@example.com" },
  { id: 3, name: "Alan Turing", email: "alan@example.com" },
];
let nextId = 4;
let search = "";
let deleted = "";

export function validEmail(email: string): boolean {
  if (email.includes(" ")) return false;
  const parts = email.split("@");
  if (parts.length !== 2 || parts[0] === "") return false;
  const d = parts[1];
  return d.length >= 3 && d.slice(1, -1).includes(".");
}

function parseRoute(hash: string): Route {
  const p = hash.replace(/^#/, "").replace(/^\/+|\/+$/g, "").split("/").filter((s) => s !== "");
  if (p.length === 0) return { kind: "list" };
  if (p.length === 1 && p[0] === "new") return { kind: "new" };
  if (p.length === 2 && /^\d+$/.test(p[1])) {
    const id = Number(p[1]);
    if (p[0] === "contact") return { kind: "contact", id };
    if (p[0] === "edit") return { kind: "edit", id };
  }
  return { kind: "missing" };
}

function go(path: string): void {
  deleted = "";
  location.hash = path;
}

const app = document.getElementById("app")!;

function el<K extends keyof HTMLElementTagNameMap>(tag: K, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (text !== undefined) e.textContent = text;
  return e;
}

function button(label: string, onClick: () => void): HTMLButtonElement {
  const b = el("button", label);
  b.type = "button";
  b.addEventListener("click", onClick);
  return b;
}

function render(): void {
  const r = parseRoute(location.hash);
  app.replaceChildren();
  if (r.kind === "list") return renderList();
  if (r.kind === "new") return renderForm(null);
  if (r.kind === "missing") return renderMissing();
  const c = contacts.find((x) => x.id === r.id);
  if (!c) return renderMissing();
  if (r.kind === "contact") {
    app.append(el("h2", c.name), el("p", c.email));
    const row = el("div");
    row.append(button("Edit", () => go(`/edit/${c.id}`)), button("Delete", () => remove(c)), button("Back", () => go("/")));
    app.append(row);
  } else {
    renderForm(c);
  }
}

function renderList(): void {
  if (deleted) app.append(el("p", deleted));
  const field = el("input");
  field.placeholder = "Search";
  field.value = search;
  const results = el("div");
  field.addEventListener("input", () => { search = field.value; fill(); });
  const top = el("div");
  top.append(field, button("New contact", () => go("/new")));
  app.append(top, results);
  function fill(): void {
    results.replaceChildren();
    const q = search.trim().toLowerCase();
    const shown = contacts
      .filter((c) => c.name.toLowerCase().includes(q) || c.email.toLowerCase().includes(q))
      .sort((a, b) => (a.name.toLowerCase() < b.name.toLowerCase() ? -1 : a.name.toLowerCase() > b.name.toLowerCase() ? 1 : a.id - b.id));
    if (contacts.length === 0) { results.append(el("p", "No contacts yet")); return; }
    if (shown.length === 0) { results.append(el("p", `No contacts match "${search.trim()}"`)); return; }
    for (const c of shown) {
      const row = el("div");
      row.append(button(c.name, () => go(`/contact/${c.id}`)));
      results.append(row);
    }
    results.append(el("p", shown.length === 1 ? "1 contact" : `${shown.length} contacts`));
  }
  fill();
}

function renderForm(c: Contact | null): void {
  const name = el("input");
  name.placeholder = "Name";
  name.value = c ? c.name : "";
  const email = el("input");
  email.placeholder = "Email";
  email.value = c ? c.email : "";
  const message = el("p");
  message.hidden = true;
  const save = (): void => {
    const n = name.value.trim(), e = email.value.trim();
    const id = c ? c.id : 0;
    const problem = n === "" ? "Name is required"
      : !validEmail(e) ? "Enter a valid email"
      : contacts.some((x) => x.id !== id && x.email.toLowerCase() === e.toLowerCase()) ? "Email already used" : "";
    if (problem) { message.textContent = problem; message.hidden = false; return; }
    if (c) {
      c.name = n; c.email = e;
      go(`/contact/${c.id}`);
    } else {
      const fresh = { id: nextId++, name: n, email: e };
      contacts.push(fresh);
      go(`/contact/${fresh.id}`);
    }
  };
  for (const f of [name, email]) f.addEventListener("keydown", (ev) => { if (ev.key === "Enter") save(); });
  const row = el("div");
  row.append(button("Save", save), button("Cancel", () => go(c ? `/contact/${c.id}` : "/")));
  app.append(name, email, message, row);
}

function remove(c: Contact): void {
  contacts = contacts.filter((x) => x.id !== c.id);
  location.hash = "/";
  deleted = `Deleted ${c.name}`;
  render();
}

function renderMissing(): void {
  app.append(el("p", "Not found"), button("Back to contacts", () => go("/")));
}

window.addEventListener("hashchange", render);
render();
