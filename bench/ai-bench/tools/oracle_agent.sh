#!/bin/sh
# A fake agent for testing the harness itself (no model involved): it first
# writes a broken program and runs the toolchain once (the "first attempt"),
# then copies the reference solution and runs the toolchain again.
# usage (from run.py): --agent 'sh tools/oracle_agent.sh {lang} {task}'
set -u
lang=$1
task=$2
bench=$(cd "$(dirname "$0")/.." && pwd)
case $lang in
  aiol)
    printf 'pub fn main() {\n  let x: Int = "not an int"\n}\n' > src/main.aiol
    aiol check
    cp -r "$bench/reference/aiol/$task/src/." src/
    aiol check && aiol test ;;
  python)
    printf 'def main(:\n' > main.py
    python3 main.py
    cp "$bench/reference/python/$task/main.py" main.py
    python3 main.py < /dev/null ;;
  rust)
    printf 'fn main() {\n    let x: i64 = "not an int";\n}\n' > main.rs
    rustc --edition 2021 -o main main.rs
    cp "$bench/reference/rust/$task/main.rs" main.rs
    rustc --edition 2021 -O -o main main.rs ;;
  *)
    echo "no oracle for $lang" >&2
    exit 1 ;;
esac
echo '{"usage": {"input_tokens": 0, "output_tokens": 0}}'
