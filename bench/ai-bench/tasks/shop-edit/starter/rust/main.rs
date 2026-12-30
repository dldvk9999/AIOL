//! Order desk: reads a catalog and an orders file and prints one report.
mod catalog;
mod discounts;
mod errors;
mod inventory;
mod money;
mod orders;
mod pricing;
mod reports;
mod shipping;
mod tax;
mod text;

use std::process::ExitCode;

const USAGE: &str = "usage: main invoice|stock|sales <catalog> <orders>";

fn read(path: &str) -> Result<String, ExitCode> {
    std::fs::read_to_string(path).map_err(|_| {
        println!("error: cannot read {path}");
        ExitCode::from(1)
    })
}

fn run() -> Result<(), ExitCode> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() != 3 || !["invoice", "stock", "sales"].contains(&args[0].as_str()) {
        println!("{USAGE}");
        return Err(ExitCode::from(2));
    }
    let (command, catalog_path, orders_path) = (&args[0], &args[1], &args[2]);
    let catalog_text = read(catalog_path)?;
    let orders_text = read(orders_path)?;
    let catalog = catalog::parse_catalog(&catalog_text).map_err(|e| {
        println!("error: {catalog_path}:{}: {}", e.line, e.message);
        ExitCode::from(1)
    })?;
    let orders = orders::parse_orders(&orders_text, &catalog).map_err(|e| {
        println!("error: {orders_path}:{}: {}", e.line, e.message);
        ExitCode::from(1)
    })?;
    let (results, _left) = inventory::check(&orders, &catalog);
    let lines = match command.as_str() {
        "invoice" => reports::invoice(&results, &catalog),
        "stock" => reports::stock(&orders, &catalog),
        _ => reports::sales(&results, &catalog),
    };
    let mut out = String::new();
    for line in lines {
        out.push_str(&line);
        out.push('\n');
    }
    print!("{out}");
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(code) => code,
    }
}
