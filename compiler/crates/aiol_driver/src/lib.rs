//! Compiler driver: package loading, the front end pipeline and builds.

pub mod build;

use aiol_diag::{Diagnostic, Diagnostics, FileId, SourceMap, Span};
use aiol_sema::{Module, Program};
use std::path::{Path, PathBuf};

/// The standard library sources, embedded in the compiler.
pub const STD_MODULES: &[(&str, &str)] = &[
    ("std.core", include_str!("../../../std/core.aiol")),
    ("std.io", include_str!("../../../std/io.aiol")),
    ("std.env", include_str!("../../../std/env.aiol")),
    ("std.fs", include_str!("../../../std/fs.aiol")),
    ("std.json", include_str!("../../../std/json.aiol")),
    ("std.http", include_str!("../../../std/http.aiol")),
    ("std.time", include_str!("../../../std/time.aiol")),
    ("std.rand", include_str!("../../../std/rand.aiol")),
    ("std.storage", include_str!("../../../std/storage.aiol")),
    ("std.ui", include_str!("../../../std/ui.aiol")),
];

#[derive(Clone, Debug, Default)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    pub capabilities: Option<Vec<String>>,
    pub targets: Vec<String>,
    pub path: PathBuf,
    /// `[app] id` (reverse domain, `dev.aiol.examples.todo`): names the app's data folder.
    pub app_id: Option<String>,
    /// `[app] display_name`: the window title.
    pub display_name: Option<String>,
    /// `[capabilities.fs] read`: the only folders `fs` may read (`None` = anywhere).
    pub fs_read: Option<Vec<String>>,
    /// `[capabilities.fs] write`: the only folders `fs` may change (also readable).
    pub fs_write: Option<Vec<String>>,
    /// `[capabilities.net] hosts`: the only hosts `std.http` may connect to.
    pub net_hosts: Option<Vec<String>>,
}

impl Manifest {
    pub fn load(root: &Path) -> Result<Manifest, String> {
        let path = root.join("aiol.toml");
        let text = std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let v: toml::Value = text.parse().map_err(|e| format!("{}: invalid TOML: {e}", path.display()))?;
        let pkg = v.get("package");
        let name = pkg.and_then(|p| p.get("name")).and_then(|n| n.as_str()).unwrap_or("app").to_string();
        let version = pkg.and_then(|p| p.get("version")).and_then(|n| n.as_str()).unwrap_or("0.1.0").to_string();
        let strs = |x: Option<&toml::Value>| -> Option<Vec<String>> { x.and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|s| s.as_str().map(String::from)).collect()) };
        let capabilities = strs(v.get("capabilities").and_then(|c| c.get("allow")));
        let targets = strs(v.get("targets").and_then(|c| c.get("build"))).unwrap_or_default();
        let app = v.get("app");
        let app_str = |k: &str| app.and_then(|a| a.get(k)).and_then(|x| x.as_str()).map(String::from);
        let caps = v.get("capabilities");
        let (mut fs_read, mut fs_write, mut net_hosts) = (None, None, None);
        for (section, keys) in [("fs", &["read", "write"][..]), ("net", &["hosts"][..])] {
            let Some(t) = caps.and_then(|c| c.get(section)) else { continue };
            let where_ = format!("{}: [capabilities.{section}]", path.display());
            let t = t.as_table().ok_or_else(|| format!("{where_} must be a table such as `{}`", if section == "fs" { "read = [\"public\"]" } else { "hosts = [\"localhost\"]" }))?;
            if !capabilities.as_ref().is_some_and(|a| a.iter().any(|c| c == section)) {
                return Err(format!("{where_} limits `{section}`, but `allow` does not list \"{section}\""));
            }
            for (k, val) in t {
                if !keys.contains(&k.as_str()) {
                    return Err(format!("{where_}: unknown key `{k}` (expected {})", keys.iter().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(" or ")));
                }
                let list: Vec<String> = match val.as_array() {
                    Some(a) if a.iter().all(|x| x.as_str().is_some_and(|s| !s.is_empty())) => a.iter().map(|x| x.as_str().unwrap().to_string()).collect(),
                    _ => return Err(format!("{where_}: `{k}` must be a list of non-empty strings")),
                };
                if k == "hosts" {
                    for h in &list {
                        let bare = h.strip_prefix("*.").unwrap_or(h);
                        if bare.is_empty() || !bare.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.') {
                            return Err(format!("{where_}: `{h}` is not a host name (write `example.org` or `*.example.org`, with no scheme, port or path)"));
                        }
                    }
                }
                let list = if k == "hosts" { list.iter().map(|h| h.to_ascii_lowercase()).collect() } else { list };
                match k.as_str() {
                    "read" => fs_read = Some(list),
                    "write" => fs_write = Some(list),
                    _ => net_hosts = Some(list),
                }
            }
        }
        Ok(Manifest { name, version, capabilities, targets, path, app_id: app_str("id"), display_name: app_str("display_name"), fs_read, fs_write, net_hosts })
    }
}

pub struct Compilation {
    pub root: PathBuf,
    pub manifest: Manifest,
    pub sources: SourceMap,
    pub diags: Diagnostics,
    pub program: Option<Program>,
    /// Source files of the package (not std): (path, module name, file id).
    pub app_files: Vec<(PathBuf, String, FileId)>,
}

impl Compilation {
    pub fn has_errors(&self) -> bool {
        self.diags.has_errors()
    }
}

/// Find the package root (directory with aiol.toml) at or above `start`.
pub fn find_root(start: &Path) -> Option<PathBuf> {
    let mut cur = std::fs::canonicalize(start).ok()?;
    loop {
        if cur.join("aiol.toml").is_file() {
            return Some(cur);
        }
        if !cur.pop() {
            return None;
        }
    }
}

fn collect_sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            collect_sources(&p, out);
        } else if p.extension().map_or(false, |e| e == "aiol") {
            out.push(p);
        }
    }
}

/// `src/x/y.aiol` → `app.x.y`.
pub fn module_name(src_dir: &Path, file: &Path) -> String {
    let rel = file.strip_prefix(src_dir).unwrap_or(file);
    let mut parts: Vec<String> = vec!["app".into()];
    for c in rel.with_extension("").components() {
        parts.push(c.as_os_str().to_string_lossy().to_string());
    }
    parts.join(".")
}

/// Options for the front end.
#[derive(Clone, Debug, Default)]
pub struct FrontOptions {
    /// Targets to check against; empty = the manifest's `[targets] build`, and so does `all`
    /// (every target when the manifest lists none).
    pub targets: Vec<String>,
    /// Unsaved editor buffers: these texts replace the files on disk
    /// (by canonical path). New files under `src/` are picked up too.
    pub overlays: std::collections::HashMap<PathBuf, String>,
}

/// Parse and analyze a package.
pub fn frontend(root: &Path, opts: &FrontOptions) -> Result<Compilation, String> {
    let manifest = Manifest::load(root)?;
    let mut sources = SourceMap::new();
    let mut diags = Diagnostics::new();
    let mut modules: Vec<Module> = Vec::new();
    let mut next_id = 0;
    for (name, text) in STD_MODULES {
        let short = name.trim_start_matches("std.");
        let fid = sources.add(PathBuf::from(format!("<std>/{short}.aiol")), format!("<std>/{short}.aiol"), text.to_string());
        let pr = aiol_syntax::parse_file(text, fid, next_id);
        next_id = pr.next_id;
        diags.extend(pr.diags);
        modules.push(Module { name: name.to_string(), file: pr.file, is_std: true });
    }
    let src_dir = root.join("src");
    let mut files = Vec::new();
    collect_sources(&src_dir, &mut files);
    for p in opts.overlays.keys() {
        if p.starts_with(&src_dir) && p.extension().map_or(false, |e| e == "aiol") && !files.contains(p) {
            files.push(p.clone());
        }
    }
    files.sort();
    if files.is_empty() {
        return Err(format!("no .aiol files in {}", src_dir.display()));
    }
    let mut app_files = Vec::new();
    for path in files {
        let text = match opts.overlays.get(&path) {
            Some(t) => t.clone(),
            None => std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?,
        };
        let display = path.strip_prefix(root).unwrap_or(&path).display().to_string();
        let fid = sources.add(path.clone(), display, text.clone());
        let pr = aiol_syntax::parse_file(&text, fid, next_id);
        next_id = pr.next_id;
        diags.extend(pr.diags);
        let mname = module_name(&src_dir, &path);
        let valid = mname.split('.').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'));
        if !valid {
            diags.push(Diagnostic::error("E1005", Span::new(fid, 0, 0), format!("file name must be snake_case to form module `{mname}`")));
        }
        app_files.push((path.clone(), mname.clone(), fid));
        modules.push(Module { name: mname, file: pr.file, is_std: false });
    }
    let targets = if opts.targets.is_empty() {
        manifest.targets.clone()
    } else if opts.targets.iter().any(|t| t == "all") {
        if manifest.targets.is_empty() { aiol_sema::TARGETS.iter().map(|s| s.to_string()).collect() } else { manifest.targets.clone() }
    } else {
        opts.targets.clone()
    };
    let sopts = aiol_sema::Options {
        capabilities: manifest.capabilities.clone(),
        manifest_path: Some(manifest.path.display().to_string()),
        targets,
        manifest_targets: manifest.targets.clone(),
    };
    let (program, sdiags) = aiol_sema::analyze(modules, sopts);
    diags.extend(sdiags);
    diags.sort();
    Ok(Compilation { root: root.to_path_buf(), manifest, sources, diags, program: Some(program), app_files })
}
