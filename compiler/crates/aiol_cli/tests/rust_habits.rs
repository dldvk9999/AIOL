//! Rust spellings (DOGFOOD rows 63-70, 74) are one error each with a fix, and `aiol fix` turns
//! them into AIOL that runs.

use std::process::Command;

const RUSTY: &str = r#"use std.io

type Bag = {
  items: List<Int>
}

impl Bag {
  fn add(&mut self, x: i64) {
    self.items.push(x)
  }
  fn expect(&self, i: usize) -> Option<i64> {
    self.items.get(i)
  }
}

fn total(xs: &Vec<i64>) -> i64 {
  xs.sum()
}

fn main() uses io {
  let mut b = Bag { items: [] }
  b.add(3)
  b.add(4)
  let mut n = total(&b.items) + (Int.parse("x") ?? 0)
  n += 1
  io.print("${n} ${n as f64 / 2.0} ${b.expect(1) ?? 0}")
}
"#;

#[test]
fn aiol_fix_turns_rust_habits_into_aiol() {
    let dir = std::env::temp_dir().join(format!("aiol-rust-habits-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("aiol.toml"), "[package]\nname = \"habits\"\n\n[capabilities]\nallow = [\"io\"]\n\n[targets]\nbuild = [\"linux\"]\n").unwrap();
    std::fs::write(dir.join("src/main.aiol"), RUSTY).unwrap();
    let aiol = env!("CARGO_BIN_EXE_aiol");
    let check = Command::new(aiol).args(["check", "--json"]).current_dir(&dir).output().unwrap();
    let text = String::from_utf8_lossy(&check.stdout).to_string();
    // One error per habit, none cascading: &mut self, &self, i64 x3, usize, Option, &Vec, let mut x2, &b, as f64, ?? on a Result.
    let errors = text.matches("\"severity\":\"error\"").count();
    assert!((11..=15).contains(&errors), "{errors} errors:\n{text}");
    let fix = Command::new(aiol).arg("fix").current_dir(&dir).output().unwrap();
    let fixed = String::from_utf8_lossy(&fix.stdout).to_string() + &String::from_utf8_lossy(&fix.stderr);
    assert!(fixed.contains("0 error(s)"), "{fixed}\n{}", std::fs::read_to_string(dir.join("src/main.aiol")).unwrap());
    let run = Command::new(aiol).arg("run").current_dir(&dir).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "8 4.0 4");
}
