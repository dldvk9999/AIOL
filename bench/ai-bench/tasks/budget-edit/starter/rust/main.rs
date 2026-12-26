//! Budget report: reads a journal from standard input and prints one report.
mod journal;
mod money;
mod report;

use std::io::Read;
use std::process::ExitCode;

const USAGE: &str = "usage: main balance | monthly | top <n>";

/// `top`'s argument: a whole number from 1 to 100.
fn parse_count(text: &str) -> Option<usize> {
    if text.is_empty() || text.len() > 3 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: usize = text.parse().ok()?;
    (1..=100).contains(&n).then_some(n)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = args.first().map(String::as_str).unwrap_or("");
    let count = match (command, args.len()) {
        ("balance" | "monthly", 1) => 0,
        ("top", 2) => match parse_count(&args[1]) {
            Some(n) => n,
            None => {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
        },
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let mut text = String::new();
    if std::io::stdin().read_to_string(&mut text).is_err() {
        eprintln!("error: input is not UTF-8");
        return ExitCode::from(1);
    }
    let entries = match journal::parse(&text) {
        Ok(entries) => entries,
        Err(message) => {
            eprintln!("error: {message}");
            return ExitCode::from(1);
        }
    };
    let lines = match command {
        "balance" => report::balance(&entries),
        "monthly" => report::monthly(&entries),
        _ => report::top(&entries, count),
    };
    for line in lines {
        println!("{line}");
    }
    ExitCode::SUCCESS
}
