type Item = { name: string; qty: number };

const items: Item[] = [];
let message = "";

const app = document.getElementById("app") as HTMLElement;
const nameField = document.createElement("input");
nameField.placeholder = "Item";
const qtyField = document.createElement("input");
qtyField.placeholder = "Qty";
const addButton = document.createElement("button");
addButton.textContent = "Add";
const form = document.createElement("div");
form.append(nameField, qtyField, addButton);
const messageEl = document.createElement("p");
const list = document.createElement("div");
app.append(form, messageEl, list);

function parseQty(text: string): number | null {
  const t = text.trim();
  if (t === "") return 1;
  if (!/^[0-9]{1,2}$/.test(t)) return null;
  const n = Number(t);
  return n >= 1 && n <= 99 ? n : null;
}

function add(): void {
  const name = nameField.value.trim();
  if (name === "") {
    message = "Enter an item name";
    return render();
  }
  const qty = parseQty(qtyField.value);
  if (qty === null) {
    message = "Quantity must be 1 to 99";
    return render();
  }
  const old = items.find((it) => it.name.toLowerCase() === name.toLowerCase());
  if (old) {
    if (old.qty + qty > 99) {
      message = "Quantity must be 1 to 99";
      return render();
    }
    old.qty += qty;
  } else {
    items.push({ name, qty });
  }
  nameField.value = "";
  qtyField.value = "";
  message = "";
  render();
}

function button(label: string, onClick: () => void): HTMLButtonElement {
  const b = document.createElement("button");
  b.textContent = label;
  b.addEventListener("click", onClick);
  return b;
}

function render(): void {
  messageEl.textContent = message;
  messageEl.hidden = message === "";
  list.replaceChildren();
  if (items.length === 0) {
    const empty = document.createElement("p");
    empty.textContent = "Your list is empty";
    list.append(empty);
    return;
  }
  items.forEach((it, i) => {
    const row = document.createElement("div");
    const text = document.createElement("span");
    text.textContent = `${it.name} × ${it.qty}`;
    row.append(
      text,
      button("+", () => { it.qty = Math.min(99, it.qty + 1); render(); }),
      button("-", () => { if (it.qty > 1) it.qty -= 1; else items.splice(i, 1); render(); }),
      button("Remove", () => { items.splice(i, 1); render(); }),
    );
    list.append(row);
  });
  const total = items.reduce((n, it) => n + it.qty, 0);
  const totalEl = document.createElement("p");
  totalEl.textContent = total === 1 ? "Total: 1 item" : `Total: ${total} items`;
  list.append(totalEl, button("Clear", () => { items.length = 0; render(); }));
}

addButton.addEventListener("click", add);
for (const f of [nameField, qtyField]) {
  f.addEventListener("keydown", (e) => { if (e.key === "Enter") add(); });
}
render();
