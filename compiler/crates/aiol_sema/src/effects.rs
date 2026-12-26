//! Effect inference and checks: undeclared effects (E3001), unused declarations
//! (W3001), the package capability cap (E3002) and the effect × target matrix
//! (E3104 / W3105). Also computes which functions may suspend (async on web).

use crate::ty::*;
use crate::Sema;
use aiol_diag::{Diagnostic, Edit, FileEdit, Fix, Span};
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

/// `None` = supported; `Some(true)` = error; `Some(false)` = warning (limited).
pub fn target_support(effect: &str, target: &str) -> Option<bool> {
    let base = effect.split('.').next().unwrap_or(effect);
    match (effect, target) {
        ("serve", "web") | ("serve", "ios") => Some(true),
        ("serve", "android") => Some(false),
        ("env", "web") | ("env", "android") | ("env", "ios") => Some(true),
        ("proc", "web") | ("proc", "android") | ("proc", "ios") => Some(true),
        ("ffi", "web") => Some(true),
        ("fs", "web") => Some(false),
        _ if base == "device" && (target == "linux" || target == "windows") => Some(false),
        _ => None,
    }
}

impl Sema {
    /// Effects of `g` as seen by its callers.
    fn visible_effects(&self, g: FnId, inferred: &[BTreeSet<String>]) -> BTreeSet<String> {
        let d = &self.prog.fns[g as usize];
        match &d.declared_effects {
            Some(es) => es.iter().map(|(n, _)| n.clone()).collect(),
            None if d.is_pub || d.abi.is_some() => BTreeSet::new(),
            None => inferred[g as usize].clone(),
        }
    }

    pub(crate) fn effects(&mut self) {
        let n = self.prog.fns.len();
        // Actual (transitive) effects of every body.
        let mut actual: Vec<BTreeSet<String>> = vec![BTreeSet::new(); n];
        loop {
            let mut changed = false;
            for f in 0..n {
                if self.prog.fns[f].abi.is_some() {
                    continue;
                }
                let mut s = actual[f].clone();
                for (g, _) in &self.prog.fns[f].calls {
                    s.extend(self.visible_effects(*g, &actual));
                }
                if s != actual[f] {
                    actual[f] = s;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        // Checks per function.
        for f in 0..n {
            let def = self.prog.fns[f].clone();
            if def.abi.is_some() || self.prog.modules[def.module as usize].is_std {
                continue;
            }
            let mut declared: Option<BTreeSet<String>> = match &def.declared_effects {
                Some(es) => Some(es.iter().map(|(n, _)| n.clone()).collect()),
                None if def.is_pub || def.is_view => Some(BTreeSet::new()),
                None => None,
            };
            // A view has `ui` without saying so.
            if def.is_view {
                if let Some(d) = &mut declared {
                    d.insert("ui".to_string());
                }
            }
            if let Some(d) = &declared {
                let missing: Vec<String> = actual[f].difference(d).cloned().collect();
                if !missing.is_empty() {
                    // Point at the first call that brings in each missing effect.
                    let mut d_ = Diagnostic::error(
                        "E3001",
                        def.name_span,
                        format!("`{}` uses {} but does not declare {}", def.name, list_effects(&missing), if missing.len() == 1 { "it" } else { "them" }),
                    );
                    for e in &missing {
                        if let Some((g, span)) = def.calls.iter().find(|(g, _)| self.visible_effects(*g, &actual).contains(e)) {
                            d_ = d_.label(*span, format!("`{}` uses `{e}`", self.prog.fns[*g as usize].name));
                        }
                    }
                    let fix = match &def.declared_effects {
                        Some(es) if !es.is_empty() => {
                            let last = es.last().unwrap().1;
                            Fix::new(format!("Declare {}", list_effects(&missing)), vec![Edit { span: last.empty_at_end(), replacement: format!(", {}", missing.join(", ")) }])
                        }
                        _ => {
                            let at = Span::new(def.span.file, def.insert_effects_at, def.insert_effects_at);
                            Fix::new(format!("Add `uses {}`", missing.join(", ")), vec![Edit { span: at, replacement: format!(" uses {}", missing.join(", ")) }])
                        }
                    };
                    let mut d_ = d_.fix(fix);
                    if def.is_pub && def.declared_effects.is_none() {
                        d_ = d_.note("public functions must list their effects so callers can see them");
                    }
                    self.diags.push(d_);
                }
                // A body with errors (say an unimported `io`) under-reports its effects:
                // "declared but never used" would then suggest deleting a needed effect.
                if !def.indirect_calls && !def.body_has_errors {
                    if let Some(es) = &def.declared_effects {
                        for (e, span) in es {
                            if !actual[f].contains(e) && BUILTIN_EFFECTS.contains(&e.as_str()) {
                                self.diags.push(Diagnostic::warning("W3001", *span, format!("`{}` declares `{e}` but never uses it", def.name)));
                            }
                        }
                    }
                }
            }
            self.prog.fns[f].effects = declared.unwrap_or_else(|| actual[f].clone());
        }
        for f in 0..n {
            if self.prog.fns[f].abi.is_some() {
                self.prog.fns[f].effects = self.visible_effects(f as FnId, &actual);
            } else if self.prog.modules[self.prog.fns[f].module as usize].is_std {
                self.prog.fns[f].effects = match &self.prog.fns[f].declared_effects {
                    Some(_) => self.visible_effects(f as FnId, &actual),
                    None => actual[f].clone(),
                };
            }
        }
        // Tests.
        for t in 0..self.prog.tests.len() {
            let mut s = BTreeSet::new();
            for (g, _) in &self.prog.tests[t].calls {
                s.extend(self.visible_effects(*g, &actual));
            }
            self.prog.tests[t].effects = s;
        }

        // Suspension (async on the web target).
        let mut susp: Vec<bool> = (0..n)
            .map(|f| {
                let d = &self.prog.fns[f];
                let effs = if d.abi.is_some() { self.visible_effects(f as FnId, &actual) } else { actual[f].clone() };
                d.indirect_calls || effs.iter().any(|e| SUSPENDING_EFFECTS.contains(&e.as_str()))
            })
            .collect();
        loop {
            let mut changed = false;
            for f in 0..n {
                if !susp[f] && self.prog.fns[f].calls.iter().any(|(g, _)| susp[*g as usize]) {
                    susp[f] = true;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        for f in 0..n {
            self.prog.fns[f].may_suspend = susp[f];
        }
        for t in 0..self.prog.tests.len() {
            let td = &self.prog.tests[t];
            let s = td.may_suspend || td.calls.iter().any(|(g, _)| susp[*g as usize]) || td.effects.iter().any(|e| SUSPENDING_EFFECTS.contains(&e.as_str()));
            self.prog.tests[t].may_suspend = s;
        }
        let ids: Vec<_> = self.lambda_info.keys().copied().collect();
        for id in ids {
            let li = &self.lambda_info[&id];
            let s = li.indirect || li.calls.iter().any(|g| susp[*g as usize]);
            self.prog.tables.lambda_suspends.insert(id, s);
        }

        self.check_capabilities(&actual);
        self.check_targets(&actual);
    }

    /// Call sites in user code that directly bring in effect `e` (callee is std).
    fn leaf_sites(&self, e: &str, actual: &[BTreeSet<String>]) -> Vec<(FnId, Span, FnId)> {
        let mut out = Vec::new();
        for (f, def) in self.prog.fns.iter().enumerate() {
            if def.abi.is_some() || self.prog.modules[def.module as usize].is_std {
                continue;
            }
            for (g, span) in &def.calls {
                let gd = &self.prog.fns[*g as usize];
                if self.prog.modules[gd.module as usize].is_std && self.visible_effects(*g, actual).contains(e) {
                    out.push((f as FnId, *span, *g));
                }
            }
        }
        out
    }

    fn check_capabilities(&mut self, actual: &[BTreeSet<String>]) {
        let Some(allow) = self.opts.capabilities.clone() else { return };
        let mut used: BTreeSet<String> = BTreeSet::new();
        for (f, def) in self.prog.fns.iter().enumerate() {
            if def.abi.is_none() && !self.prog.modules[def.module as usize].is_std {
                used.extend(actual[f].iter().cloned());
            }
        }
        for t in &self.prog.tests {
            used.extend(t.effects.iter().cloned());
        }
        let mut reported: HashSet<String> = HashSet::new();
        for e in used {
            if allow.contains(&e) || reported.contains(&e) {
                continue;
            }
            reported.insert(e.clone());
            let mut sites = self.leaf_sites(&e, actual);
            let span = match sites.first() {
                Some((_, s, _)) => *s,
                None => {
                    // Only reached from tests.
                    let mut sp = None;
                    for t in &self.prog.tests {
                        if let Some((_, s)) = t.calls.iter().find(|(g, _)| self.visible_effects(*g, actual).contains(&e)) {
                            sp = Some(*s);
                            break;
                        }
                    }
                    match sp {
                        Some(s) => s,
                        None => continue,
                    }
                }
            };
            let mut d = Diagnostic::error("E3002", span, format!("effect `{e}` is not allowed by this package's capabilities"))
                .note(format!("aiol.toml [capabilities] allow = [{}]", allow.iter().map(|a| format!("\"{a}\"")).collect::<Vec<_>>().join(", ")));
            for (_, s, g) in sites.drain(..).skip(1).take(3) {
                d = d.label(s, format!("also uses `{e}` via `{}`", self.prog.fns[g as usize].name));
            }
            if let Some(path) = &self.opts.manifest_path {
                d = d.fix(Fix {
                    title: format!("Allow `{e}` in aiol.toml"),
                    auto_applicable: false,
                    edits: Vec::new(),
                    file_edits: vec![FileEdit { path: path.clone(), find: "allow = [".into(), replace: format!("allow = [\"{e}\", ") }],
                });
            }
            self.diags.push(d);
        }
    }

    fn check_targets(&mut self, actual: &[BTreeSet<String>]) {
        let Some(main) = self.prog.main else { return };
        let targets = self.opts.targets.clone();
        // Reachable functions from main with BFS parents.
        let mut parent: HashMap<FnId, (FnId, Span)> = HashMap::new();
        let mut seen: HashSet<FnId> = HashSet::new();
        let mut q = VecDeque::new();
        q.push_back(main);
        seen.insert(main);
        while let Some(f) = q.pop_front() {
            for (g, span) in &self.prog.fns[f as usize].calls {
                if seen.insert(*g) {
                    parent.insert(*g, (f, *span));
                    q.push_back(*g);
                }
            }
        }
        let effects_main = &actual[main as usize];
        let mut done: HashSet<(String, String)> = HashSet::new();
        for t in &targets {
            for e in effects_main {
                let Some(is_err) = target_support(e, t) else { continue };
                if !done.insert((e.clone(), t.clone())) {
                    continue;
                }
                // Find a reachable std fn with this effect.
                let leaf = seen.iter().copied().filter(|g| {
                    let gd = &self.prog.fns[*g as usize];
                    gd.abi.is_some() && self.visible_effects(*g, actual).contains(e)
                }).min();
                let Some(leaf) = leaf else { continue };
                let mut path = vec![self.prog.fns[leaf as usize].qual.clone()];
                let mut cur = leaf;
                let mut first_span = None;
                while let Some((p, span)) = parent.get(&cur) {
                    path.push(self.prog.fns[*p as usize].qual.clone());
                    first_span = Some(*span);
                    cur = *p;
                }
                path.reverse();
                let span = first_span.unwrap_or(self.prog.fns[main as usize].name_span);
                let d = if is_err {
                    let help = if self.opts.manifest_targets.contains(t) {
                        format!("remove `{t}` from [targets] build, or keep `{e}` behind a separate entry point for native targets")
                    } else if self.opts.manifest_targets.is_empty() {
                        format!("this package lists no [targets] build; list the targets it ships to in aiol.toml (`build = [\"linux\"]` under `[targets]`), or check without `{t}`")
                    } else {
                        format!("`{t}` is not in this package's [targets] build ({}), so it need not be checked or built; drop `--target {t}`", self.opts.manifest_targets.join(", "))
                    };
                    Diagnostic::error("E3104", span, format!("effect `{e}` is not available on target `{t}`")).help(help)
                } else {
                    Diagnostic::warning("W3105", span, format!("effect `{e}` is limited on target `{t}`"))
                };
                self.diags.push(d.with_path(path));
            }
        }
    }
}

fn list_effects(es: &[String]) -> String {
    es.iter().map(|e| format!("`{e}`")).collect::<Vec<_>>().join(", ")
}
