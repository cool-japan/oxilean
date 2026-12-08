//! **Parsers of the toolchain's `def` records, asked for at run time** (the gatekeeper's fixes
//! GK-1 and GK-2 of wave W9; the mechanism of phase 3c's category antiquotation, generalised).
//!
//! Some parsers Lean builds inside a primitive or inside a hand-written parser function are
//! **definitions of the grammar**, not code: `mkAntiquot` (`Lean/Parser/Basic.lean:1861`),
//! `antiquotExpr` (Basic.lean:1814, used by `tokenAntiquotFn`), `mkCategoryAntiquotParser`
//! (`Lean/Parser/Extension.lean:478`, used by `categoryParserFnImpl`). The engine algebra has no
//! compiler when it builds the function of a native, so such a function names the definition and
//! its arguments ([`ToolchainApp`]) and asks the environment of the run for the parser
//! ([`crate::parser::ParserEnv::toolchain_parser`]). An environment whose builder has a compiler
//! over the toolchain grammar evaluates the `def` record with the arguments
//! ([`eval_toolchain_app`]) once per application ([`ToolchainParsers`]); nothing of the
//! definition is written in Rust. An environment that cannot evaluate the toolchain's
//! definitions answers with the named gap of the definition ([`toolchain_gap_fn`]).
//!
//! The applications are pure values (Lean builds them anew on every call; building them once is
//! not observable), and they are asked for only on the inputs that reach them (after a `$` or a
//! `%`), so the hot paths do not pay for the lookup.
//!
//! Users today:
//!
//! | user | Lean | application |
//! |---|---|---|
//! | [`crate::engine::algebra::native_fn`] for `Lean.Parser.fieldIdx` | `fieldIdx := withAntiquot (mkAntiquot "fieldIdx" `fieldIdx) { fn := fieldIdxFn, .. }` (Basic.lean:2037) | [`ToolchainApp::mk_antiquot`] |
//! | [`crate::engine::choice::token_antiquot_fn`] | `tokenAntiquotFn` (Basic.lean:1816) runs `antiquotExpr` | [`ToolchainApp::constant`] of [`ANTIQUOT_EXPR`] |
//! | [`crate::engine::category`] | `mkCategoryAntiquotParserFn kind` (Extension.lean:482) | [`ToolchainApp::category_antiquot`] |
//!
//! A native of phase 3e whose Lean body applies `mkAntiquot` calls [`toolchain_fn`] with
//! [`ToolchainApp::mk_antiquot`] in the same way.

use super::core_env::EngineCompiler;
use super::gaps::not_implemented_fn;
use crate::grammar::{CompileError, GrammarCompiler, Value};
use crate::name::Name;
use crate::parser::{Parser, ParserContext, ParserFn, ParserState};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// `Lean.Parser.mkAntiquot` (Basic.lean:1861).
pub const MK_ANTIQUOT: &str = "Lean.Parser.mkAntiquot";

/// `Lean.Parser.antiquotExpr` (Basic.lean:1814).
pub const ANTIQUOT_EXPR: &str = "Lean.Parser.antiquotExpr";

/// `Lean.Parser.mkCategoryAntiquotParser` (Extension.lean:478); also the name of the gap an
/// environment without the toolchain's records gives for a category antiquotation.
pub const CATEGORY_ANTIQUOT: &str = "Lean.Parser.mkCategoryAntiquotParser";

/// An argument of a toolchain definition.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ToolchainArg {
    /// A `String`.
    Str(String),
    /// A `Name` (also a `SyntaxNodeKind`).
    Name(Name),
    /// A `Bool`.
    Bool(bool),
    /// A `Nat`.
    Nat(u64),
}

impl ToolchainArg {
    fn value(&self) -> Value<Parser> {
        match self {
            ToolchainArg::Str(s) => Value::Str(Arc::from(s.as_str())),
            ToolchainArg::Name(n) => Value::Name(n.clone()),
            ToolchainArg::Bool(b) => Value::Bool(*b),
            ToolchainArg::Nat(n) => Value::Nat(*n),
        }
    }
}

/// A toolchain definition applied to arguments: every parameter is given, defaults included
/// (the dump writes the defaults of a call explicitly too, and a definition is applied to all of
/// its parameters at once).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ToolchainApp {
    /// The definition.
    pub decl: Name,
    /// Its arguments, in the order of its parameters.
    pub args: Vec<ToolchainArg>,
}

impl ToolchainApp {
    /// A definition without parameters (a constant such as [`ANTIQUOT_EXPR`]).
    pub fn constant(decl: &str) -> ToolchainApp {
        ToolchainApp {
            decl: Name::dotted(decl),
            args: Vec::new(),
        }
    }

    /// `mkAntiquot name kind anonymous isPseudoKind` (Basic.lean:1861; Lean's defaults are
    /// `anonymous := true`, `isPseudoKind := false`).
    pub fn mk_antiquot(
        name: &str,
        kind: Name,
        anonymous: bool,
        is_pseudo_kind: bool,
    ) -> ToolchainApp {
        ToolchainApp {
            decl: Name::dotted(MK_ANTIQUOT),
            args: vec![
                ToolchainArg::Str(name.to_owned()),
                ToolchainArg::Name(kind),
                ToolchainArg::Bool(anonymous),
                ToolchainArg::Bool(is_pseudo_kind),
            ],
        }
    }

    /// `mkCategoryAntiquotParser kind` (Extension.lean:478).
    pub fn category_antiquot(kind: Name) -> ToolchainApp {
        ToolchainApp {
            decl: Name::dotted(CATEGORY_ANTIQUOT),
            args: vec![ToolchainArg::Name(kind)],
        }
    }
}

/// The function an environment without the toolchain's definitions gives for `app`: the named
/// gap of the definition.
pub fn toolchain_gap_fn(app: &ToolchainApp) -> ParserFn {
    not_implemented_fn(app.decl.clone())
}

/// The parser of `app`: the `def` record of the compiler's grammar applied to the arguments.
pub fn eval_toolchain_app(
    compiler: &EngineCompiler,
    app: &ToolchainApp,
) -> Result<Parser, CompileError> {
    let def = compiler.eval_const(&app.decl)?;
    match def {
        Value::Fn(f) => {
            let args: Vec<Value<Parser>> = app.args.iter().map(ToolchainArg::value).collect();
            f(&args)?.into_parser()
        }
        other if app.args.is_empty() => other.into_parser(),
        other => Err(CompileError::TypeMismatch {
            expected: "function",
            found: other.kind_name(),
        }),
    }
}

/// The applications of one compiler, each evaluated once ([`eval_toolchain_app`]); one that does
/// not evaluate (a grammar without the toolchain's records) is the named gap
/// ([`toolchain_gap_fn`]).
#[derive(Default)]
pub struct ToolchainParsers {
    built: Mutex<HashMap<ToolchainApp, ParserFn>>,
}

impl ToolchainParsers {
    /// Nothing evaluated yet.
    pub fn new() -> ToolchainParsers {
        ToolchainParsers::default()
    }

    /// The function of `app`.
    pub fn parser_fn(&self, compiler: &EngineCompiler, app: &ToolchainApp) -> ParserFn {
        if let Some(hit) = self
            .built
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(app)
        {
            return hit.clone();
        }
        let built = match eval_toolchain_app(compiler, app) {
            Ok(p) => p.func,
            Err(_) => toolchain_gap_fn(app),
        };
        self.built
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(app.clone(), built.clone());
        built
    }
}

/// The function that runs `app`'s parser as the environment of the run gives it
/// ([`crate::parser::ParserEnv::toolchain_parser`]).
pub fn toolchain_fn(app: ToolchainApp) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let f = c.module.env.toolchain_parser(&app);
        f(c, s)
    })
}
