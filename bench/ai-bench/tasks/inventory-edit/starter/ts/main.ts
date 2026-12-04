// Inventory: stock counts kept in inventory.json.
import * as fs from "node:fs";

const FILE = "inventory.json";
const USAGE = "usage: inventory add <sku> <qty> | remove <sku> <qty> | show";

type Stock = Record<string, number>;

function usage(): never {
  console.error(USAGE);
  process.exit(2);
}

function load(): Stock {
  if (!fs.existsSync(FILE)) return {};
  return JSON.parse(fs.readFileSync(FILE, "utf8")) as Stock;
}

function save(stock: Stock): void {
  fs.writeFileSync(FILE, JSON.stringify(stock));
}

function parseQty(text: string): number {
  if (!/^[0-9]+$/.test(text) || Number(text) === 0) {
    console.error("error: invalid quantity");
    process.exit(1);
  }
  return Number(text);
}

function change(stock: Stock, sku: string, delta: number): number {
  stock[sku] = (stock[sku] ?? 0) + delta;
  return stock[sku];
}

function main(): void {
  const args = process.argv.slice(2);
  if (args.length === 0) usage();
  const cmd = args[0];
  const stock = load();
  if (cmd === "add" || cmd === "remove") {
    if (args.length !== 3) usage();
    const sku = args[1];
    const qty = parseQty(args[2]);
    const updated = change(stock, sku, cmd === "add" ? qty : -qty);
    save(stock);
    console.log(`${sku} ${updated}`);
  } else if (cmd === "show") {
    const skus = Object.keys(stock).sort();
    if (skus.length === 0) console.log("empty");
    for (const sku of skus) console.log(`${sku} ${stock[sku]}`);
  } else {
    usage();
  }
}

main();
