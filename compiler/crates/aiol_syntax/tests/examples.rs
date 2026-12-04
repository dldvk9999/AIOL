use aiol_diag::FileId;
use aiol_syntax::{format_file, parse_file};
use std::path::{Path, PathBuf};

fn aiol_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            aiol_files(&p, out);
        } else if p.extension().map_or(false, |x| x == "aiol") {
            out.push(p);
        }
    }
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").canonicalize().unwrap()
}

#[test]
fn examples_parse_and_format_idempotently() {
    let mut files = Vec::new();
    aiol_files(&repo_root().join("examples"), &mut files);
    aiol_files(&repo_root().join("compiler/tests/fixtures"), &mut files);
    assert!(!files.is_empty());
    for f in files {
        let src = std::fs::read_to_string(&f).unwrap();
        let r = parse_file(&src, FileId(0), 0);
        let errors: Vec<_> = r.diags.items.iter().filter(|d| d.is_error()).collect();
        assert!(errors.is_empty(), "{}: {:?}", f.display(), errors);
        let once = format_file(&src, &r.file);
        let r2 = parse_file(&once, FileId(0), 0);
        assert!(!r2.diags.has_errors(), "{}: formatted output does not parse:\n{once}\n{:?}", f.display(), r2.diags.items);
        let twice = format_file(&once, &r2.file);
        assert_eq!(once, twice, "{}: formatter not idempotent", f.display());
        // Comments must survive.
        assert_eq!(r.file.comments.len(), r2.file.comments.len(), "{}: comments lost", f.display());
    }
}

#[test]
fn examples_are_already_formatted() {
    let mut files = Vec::new();
    aiol_files(&repo_root().join("examples"), &mut files);
    let mut bad = Vec::new();
    for f in files {
        let src = std::fs::read_to_string(&f).unwrap();
        let r = parse_file(&src, FileId(0), 0);
        let once = format_file(&src, &r.file);
        if once != src {
            for (i, (a, b)) in src.lines().zip(once.lines()).enumerate() {
                if a != b {
                    bad.push(format!("{}:{}\n  src: {a}\n  fmt: {b}", f.display(), i + 1));
                    break;
                }
            }
            if src.lines().count() != once.lines().count() {
                bad.push(format!("{}: line count {} vs {}", f.display(), src.lines().count(), once.lines().count()));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
