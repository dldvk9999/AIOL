//! Semantic analysis: name resolution, type inference and checking,
//! exhaustiveness, effect inference and the capability / target checks.

pub mod program;
pub mod ty;

mod check;
mod collect;
mod effects;
mod pat;

pub use program::*;
pub use ty::*;

use aiol_diag::{Diagnostics, Span};
use std::collections::HashMap;

/// Build targets known to the compiler.
pub const TARGETS: &[&str] = &["linux", "windows", "web", "android", "ios"];

#[derive(Clone, Debug, Default)]
pub struct Options {
    /// `[capabilities] allow` from aiol.toml. `None` = no manifest (no cap).
    pub capabilities: Option<Vec<String>>,
    /// Path of the manifest, for fix-its that edit it.
    pub manifest_path: Option<String>,
    /// Targets to check the effect matrix against.
    pub targets: Vec<String>,
    /// The manifest's `[targets] build`, for advice on target errors.
    pub manifest_targets: Vec<String>,
}

pub(crate) struct LambdaInfo {
    pub calls: Vec<FnId>,
    pub indirect: bool,
}

pub struct Sema {
    pub(crate) prog: Program,
    pub(crate) diags: Diagnostics,
    pub(crate) opts: Options,
    pub(crate) scopes: Vec<collect::ModScope>,
    pub(crate) deps: HashMap<ModId, Vec<(ModId, Span)>>,
    pub(crate) core_module: Option<ModId>,
    /// Inference variables.
    pub(crate) vars: Vec<Option<Ty>>,
    pub(crate) cx: check::BodyCx,
    pub(crate) lambda_info: HashMap<aiol_syntax::ast::ExprId, LambdaInfo>,
    /// `let`/`var` keyword span of each local, for "make it `var`" fixes.
    pub(crate) decl_kw: HashMap<LocalId, Span>,
    /// Functions whose body is being checked (for return-type inference cycles).
    pub(crate) in_progress: Vec<FnId>,
    /// Explicit type arguments of a call being checked (`json.decode<Store>(text)`), by call expression.
    pub(crate) explicit_targs: HashMap<aiol_syntax::ast::ExprId, (Vec<Ty>, Span)>,
}

/// Analyze a whole program. `modules` must contain `std.core`.
pub fn analyze(modules: Vec<Module>, opts: Options) -> (Program, Diagnostics) {
    let core_module = modules.iter().position(|m| m.name == "std.core").map(|i| i as ModId);
    let mut s = Sema {
        prog: Program {
            modules,
            adts: Vec::new(),
            fns: Vec::new(),
            consts: Vec::new(),
            tests: Vec::new(),
            tables: Tables::default(),
            methods: HashMap::new(),
            main: None,
            main_view: false,
            known: Known::default(),
        },
        diags: Diagnostics::default(),
        opts,
        scopes: Vec::new(),
        deps: HashMap::new(),
        core_module,
        vars: Vec::new(),
        cx: check::BodyCx::default(),
        lambda_info: HashMap::new(),
        decl_kw: HashMap::new(),
        explicit_targs: HashMap::new(),
        in_progress: Vec::new(),
    };
    s.collect();
    s.check_all();
    s.zonk_all();
    s.effects();
    s.diags.sort();
    (s.prog, s.diags)
}
