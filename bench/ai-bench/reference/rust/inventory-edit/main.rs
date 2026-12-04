//! Inventory: stock counts kept in inventory.json.
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process;

const FILE: &str = "inventory.json";
const USAGE: &str = "usage: inventory add <sku> <qty> | remove <sku> <qty> | show";

type Stock = BTreeMap<String, i64>;

fn usage() -> ! {
    eprintln!("{}", USAGE);
    process::exit(2);
}

/// Reads the `{"sku": qty, ...}` object that `save` writes.
fn load() -> Stock {
    let mut stock = Stock::new();
    if !Path::new(FILE).exists() {
        return stock;
    }
    let text = fs::read_to_string(FILE).expect("cannot read inventory.json");
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '"' {
            continue;
        }
        let mut key = String::new();
        while let Some(k) = chars.next() {
            match k {
                '"' => break,
                '\\' => key.push(chars.next().unwrap_or('\\')),
                _ => key.push(k),
            }
        }
        let mut num = String::new();
        while let Some(&n) = chars.peek() {
            if n == ',' || n == '}' {
                break;
            }
            if n == '-' || n.is_ascii_digit() {
                num.push(n);
            }
            chars.next();
        }
        stock.insert(key, num.parse().expect("corrupt inventory.json"));
    }
    stock
}

fn save(stock: &Stock) {
    let items: Vec<String> = stock
        .iter()
        .map(|(sku, qty)| format!("\"{}\":{}", sku.replace('\\', "\\\\").replace('"', "\\\""), qty))
        .collect();
    fs::write(FILE, format!("{{{}}}", items.join(","))).expect("cannot write inventory.json");
}

fn parse_qty(text: &str) -> i64 {
    match text.parse::<i64>() {
        Ok(n) if n > 0 && text.bytes().all(|b| b.is_ascii_digit()) => n,
        _ => {
            eprintln!("error: invalid quantity");
            process::exit(1);
        }
    }
}

fn change(stock: &mut Stock, sku: &str, delta: i64) -> i64 {
    let qty = stock.entry(sku.to_string()).or_insert(0);
    *qty += delta;
    *qty
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        usage();
    }
    let cmd = args[0].as_str();
    let mut stock = load();
    match cmd {
        "add" | "remove" => {
            if args.len() != 3 {
                usage();
            }
            let sku = &args[1];
            let qty = parse_qty(&args[2]);
            if cmd == "remove" && stock.get(sku.as_str()).copied().unwrap_or(0) < qty {
                eprintln!("error: not enough {}", sku);
                process::exit(1);
            }
            let new = change(&mut stock, sku, if cmd == "add" { qty } else { -qty });
            save(&stock);
            println!("{} {}", sku, new);
        }
        "show" => {
            if stock.is_empty() {
                println!("empty");
            }
            for (sku, qty) in &stock {
                println!("{} {}", sku, qty);
            }
        }
        "low" if args.len() == 2 && !args[1].is_empty() && args[1].bytes().all(|b| b.is_ascii_digit()) => {
            let threshold: i64 = args[1].parse().unwrap_or(i64::MAX);
            let mut low: Vec<(i64, &String)> = stock.iter().filter(|(_, &q)| q < threshold).map(|(s, &q)| (q, s)).collect();
            low.sort();
            if low.is_empty() {
                println!("all stocked");
            }
            for (qty, sku) in low {
                println!("{} {}", sku, qty);
            }
        }
        _ => usage(),
    }
}
