type Product = { id: number; name: string; price_cents: number; stock: number };
type Detail = Product & { description: string };

const app = document.getElementById("app")!;
let search = "";
let sort: "name" | "price" = "name";
let limit = 5;
let generation = 0;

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

export function money(cents: number): string {
  const whole = String(Math.floor(cents / 100)).replace(/\B(?=(\d{3})+(?!\d))/g, ",");
  return `$${whole}.${String(cents % 100).padStart(2, "0")}`;
}

function priceLine(p: Product): string {
  return p.stock === 0 ? `${money(p.price_cents)} · sold out` : `${money(p.price_cents)} · ${p.stock} in stock`;
}

const isCount = (v: unknown): v is number => typeof v === "number" && Number.isInteger(v) && v >= 0;
const isProduct = (v: any): v is Product =>
  v !== null && typeof v === "object" && Number.isInteger(v.id) && typeof v.name === "string" && isCount(v.price_cents) && isCount(v.stock);

async function load<T>(url: string, what: string, ok: (v: unknown) => v is T): Promise<T | string> {
  let res: Response;
  try {
    res = await fetch(url, { cache: "no-store" });
  } catch {
    return `Could not load ${what}`;
  }
  if (res.status !== 200) return `Could not load ${what} (HTTP ${res.status})`;
  try {
    const v = JSON.parse(await res.text());
    return ok(v) ? v : `Could not load ${what} (bad data)`;
  } catch {
    return `Could not load ${what} (bad data)`;
  }
}

function route(): number | null {
  const m = /^#\/product\/(\d+)\/?$/.exec(location.hash);
  return m ? Number(m[1]) : null;
}

async function render(): Promise<void> {
  const gen = ++generation;
  const id = route();
  app.replaceChildren(el("p", id === null ? "Loading products…" : "Loading product…"));
  if (id === null) {
    const r = await load("products.json", "products", (v): v is Product[] => Array.isArray(v) && v.every(isProduct));
    if (gen !== generation) return;
    app.replaceChildren();
    if (typeof r === "string") {
      app.append(el("p", r), button("Retry", () => render()));
      return;
    }
    showList(r);
  } else {
    const r = await load(`product-${id}.json`, "product", (v): v is Detail => isProduct(v) && typeof (v as any).description === "string");
    if (gen !== generation) return;
    app.replaceChildren();
    if (typeof r === "string") app.append(el("p", r));
    else app.append(el("h2", r.name), el("p", priceLine(r)), el("p", r.description));
    app.append(button("Back", () => { location.hash = "/"; }));
  }
}

function showList(all: Product[]): void {
  const field = el("input");
  field.placeholder = "Search";
  field.value = search;
  const rows = el("div");
  field.addEventListener("input", () => { search = field.value; limit = 5; fill(); });
  const top = el("div");
  top.append(field, button("By name", () => { sort = "name"; limit = 5; fill(); }), button("By price", () => { sort = "price"; limit = 5; fill(); }));
  app.append(top, rows);
  const byName = (a: Product, b: Product): number => {
    const x = a.name.toLowerCase(), y = b.name.toLowerCase();
    return x < y ? -1 : x > y ? 1 : a.id - b.id;
  };
  function fill(): void {
    rows.replaceChildren();
    const q = search.trim();
    const found = all.filter((p) => p.name.toLowerCase().includes(q.toLowerCase()));
    if (all.length === 0) { rows.append(el("p", "No products yet")); return; }
    if (found.length === 0) { rows.append(el("p", `No products match "${q}"`)); return; }
    found.sort(sort === "name" ? byName : (a, b) => a.price_cents - b.price_cents || byName(a, b));
    rows.append(el("p", found.length === 1 ? "1 product" : `${found.length} products`));
    for (const p of found.slice(0, limit)) {
      const row = el("div");
      row.append(button(p.name, () => { location.hash = `/product/${p.id}`; }), el("span", priceLine(p)));
      rows.append(row);
    }
    if (found.length > limit) rows.append(button("Show more", () => { limit += 5; fill(); }));
  }
  fill();
}

window.addEventListener("hashchange", () => { render(); });
render();
