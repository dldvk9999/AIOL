// Order desk: reads a catalog and an orders file and prints one report.
import { readFileSync } from "node:fs";
import * as inventory from "./inventory.ts";
import * as reports from "./reports.ts";
import { parseCatalog } from "./catalog.ts";
import { ShopError } from "./errors.ts";
import { parseOrders } from "./orders.ts";

const USAGE = "usage: main invoice|stock|sales <catalog> <orders>";

function read(path: string): string {
  try {
    return readFileSync(path, "utf8");
  } catch {
    console.log(`error: cannot read ${path}`);
    process.exit(1);
  }
}

function main(): void {
  const args = process.argv.slice(2);
  if (args.length !== 3 || !["invoice", "stock", "sales"].includes(args[0])) {
    console.log(USAGE);
    process.exit(2);
  }
  const [command, catalogPath, ordersPath] = args;
  const catalogText = read(catalogPath);
  const ordersText = read(ordersPath);
  let catalog;
  try {
    catalog = parseCatalog(catalogText);
  } catch (e) {
    if (!(e instanceof ShopError)) throw e;
    console.log(`error: ${catalogPath}:${e.line}: ${e.message}`);
    process.exit(1);
  }
  let orders;
  try {
    orders = parseOrders(ordersText, catalog);
  } catch (e) {
    if (!(e instanceof ShopError)) throw e;
    console.log(`error: ${ordersPath}:${e.line}: ${e.message}`);
    process.exit(1);
  }
  const [results] = inventory.check(orders, catalog);
  let lines: string[];
  if (command === "invoice") lines = reports.invoice(results, catalog);
  else if (command === "stock") lines = reports.stock(orders, catalog);
  else lines = reports.sales(results, catalog);
  process.stdout.write(lines.map((l) => l + "\n").join(""));
}

main();
