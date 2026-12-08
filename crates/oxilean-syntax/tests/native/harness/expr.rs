//! **The case language of the native oracles** (W10 decision N5.2 point 1 (a), (b)): the case
//! language of the engine oracles ([`crate::engine::expr`], whose reader and evaluator are
//! reused) extended by
//!
//! * **full constant names**: an identifier means what `open Lean Parser` makes of it in Lean,
//!   so `x` is one of `x`, `Lean.x`, `Lean.Parser.x` (Lean's candidates: the root namespace and
//!   the two open namespaces; `_root_.x` names only `x`). The candidate that exists is taken:
//!   a function of the token reader of [`crate::engine::expr::BUILTINS`], a native function or
//!   function map of the engine, a native of the registry or a `def`/parser record of the
//!   grammar (the compiler; only [`CompileError::UnknownConstant`] counts as absent), or a
//!   **helper** of the registry (below). Two existing candidates are an error (Lean reports the
//!   ambiguity too; the case writes the full name). Wrapper defs (`Lean.Parser.Command.docComment`, `Mathlib.CrossRef.stacksTagParser`,
//!   `Mathlib.Tactic.superscript`) are constants like any other.
//! * **mangled private names** (`_private.Lean.DocString.Parser.0.Lean.Doc.Parser.withTrailing`),
//!   optionally with their Lean type as an ascription `(name : T)`. The Rust side evaluates the
//!   name like any other constant (registry or compiler); the type is for the generated Lean
//!   program only, which takes the constant with `env.evalConst T {} name` ([`super::lean`]).
//!   Without an ascription the program takes the type from the toolchain's signature dump
//!   (`data/core.signatures.jsonl`); a private name with neither is an error of the generator.
//!
//!   A name is read as Lean's tokenizer reads an identifier where the case language could
//!   otherwise cut it (S0e): a quote after an identifier character continues the name
//!   (`…Lean.Doc.Parser.atomicFn'`; Lean's `isIdRest`, `Init/Meta/Defs.lean:133`), while a quote
//!   anywhere else starts a character literal (`'a'`); a component in guillemets is one piece
//!   up to its closing guillemet (`Lean.Html.Syntax.«html%»`, `….«term_::_»`). The text the
//!   generated Lean program contains stays what the case wrote.
//!
//! * **character predicates** (S0e): a `Char → Bool` argument of a function of the token reader
//!   (`takeWhileFn`, `takeWhile1Fn`, `takeUntilFn`, `satisfyFn`) or of a helper is a predicate of
//!   Lean's `Char` (`Char.isDigit`, `Char.isAlpha`, `Char.isWhitespace`), a function value of
//!   the grammar data by its id (the private predicates of `Lean.Html.Syntax`), or **a
//!   predicate a family declares**: a helper whose builder returns
//!   [`oxilean_syntax::native::registry::predicate`]. All three are read by
//!   [`oxilean_syntax::native::registry::char_predicate`] (`FnArgs::char_pred` in a helper's
//!   builder). A predicate that is not declared has no port: the case is `Unported` by the
//!   predicate's name.
//!
//! * **helpers** (S0c2): a Lean function that is no constant of the grammar data and no native
//!   (`Lean.Doc.Parser.documentFn`, the private `…atomicFn'`, a function of
//!   `Mathlib/Util/Superscript.lean`) is found through the registry's helper table
//!   ([`oxilean_syntax::native::registry::HelperDef`], listed by its family beside the
//!   natives): the candidate whose full name is a declared helper exists, and its value is the
//!   helper's builder applied to the case's arguments (none for a bare name). A name that is
//!   both a helper and something the compiler or the engine answers for is an error here (and
//!   a failure of the registry's closure test). The tests of the harness add the helpers of a
//!   test family for one thread with [`with_families`], and hide the helpers and function maps
//!   of a family of the registry for one thread with [`hiding_families`].
//!
//! * **character mappings** (the merge of the family `script`): a `mapping` record of the
//!   grammar data (`Mathlib.Tactic.Superscript.Mapping.superscript`, `.subscript`, Mathlib's
//!   layer) is a constant like any other: the candidate exists when the compiler's grammar has
//!   the record ([`oxilean_syntax::grammar::ConstSource::mapping`], the lookup the compiler's
//!   own `mapping` node uses), and its value is [`Value::Mapping`].
//!
//! * **structure values** (S0c1b; the reader's forms of `tests/engine/expr.rs`): `{}`,
//!   `{ f := v, … }`, `none`, `some v`, list and array literals, `⟨a, b⟩`, `.c a b`, `(v : T)`.
//!   Their parts are evaluated here (identifiers inside resolve as above) to the grammar's value
//!   forms ([`Value::Struct`], [`Value::Opt`], [`Value::List`], [`Value::Ctor`]); the Lean side
//!   gets the text as written.
//!
//! **A constant without a port** ([`EvalError::NoPort`]): an identifier that resolves to nothing
//! on the Rust side (Verso's `Lean.Doc.Parser.documentFn` before the Verso track) does not stop
//! the evaluation with an anonymous error: an application of it evaluates its arguments (any
//! error there other than another constant without a port is reported) and then names the
//! constant; a bare one names itself (after the engine's own names: character predicates). The
//! replay turns it into the counted outcome `Unported` when real Lean has a line for the case
//! (Lean elaborated the name, so it is no misspelling), and into a broken case otherwise.
//!
//! The engine's special forms `adaptCacheableContext f p`, `withTokenAdded tk p` and the
//! functions of the token reader ([`BUILTINS`]): their arguments are evaluated **here** (since
//! S0c2: the comment author's `adaptCacheableContext (ctxForbid "/--")
//! (Lean.Doc.Parser.withoutVersoSyntax …)` names a constant outside `Lean.Parser`, which the
//! engine's evaluator alone cannot read), so full names, natives of every family and helpers
//! work inside them; the context function `f` (`ctxPrec n`, `ctxForbid tk`, `ctxSaved n`), the
//! token wrapper and the reader function itself are the engine's
//! ([`engine_expr::adapt_form`], [`engine_expr::token_added_form`],
//! [`engine_expr::builtin_applied`]).

use crate::engine::expr::{self as engine_expr, EngineCompiler, Expr, BUILTINS};
use oxilean_syntax::command::outcome::{Binder, ParamDefault};
use oxilean_syntax::command::pdef::{core_const_info, ConstInfo};
use oxilean_syntax::engine::choice::{not_followed_by_fn, orelse_fn};
use oxilean_syntax::engine::fnmap::parser_fn_map;
use oxilean_syntax::engine::sequence::{andthen_fn, error_fn, node_fn};
use oxilean_syntax::grammar::{
    native_function, parser_fn_map_function, CompileError, ConstSource, GrammarCompiler, Value,
};
use oxilean_syntax::name::{is_id_rest, Name};
use oxilean_syntax::native::registry::{self, fn_value, Family, FnArgs, HelperDef};
use oxilean_syntax::parser::Parser;
use oxilean_syntax::syntax::kinds;
use oxilean_syntax::token::leaves::{ident_fn, symbol_fn};
use oxilean_syntax::token::reader::token_fn;
use oxilean_syntax::token::{raw_ident_fn, whitespace};
use std::cell::RefCell;
use std::sync::Arc;

thread_local! {
    /// What the helpers evaluated on this thread printed on Lean's standard error since the last
    /// [`take_helper_stderr`] (the merge of the family `script`: `mkMapping`'s failed `assert!`,
    /// `Mathlib/Util/Superscript.lean:53-56`; the replay adds the lines to the case's state).
    static HELPER_STDERR: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// The lines the helpers printed on Lean's standard error since the last call (one entry per
/// print, as [`oxilean_syntax::parser::ParserState::lean_stderr`] holds them).
pub fn take_helper_stderr() -> Vec<String> {
    HELPER_STDERR.with(|e| std::mem::take(&mut *e.borrow_mut()))
}

thread_local! {
    /// The families whose helpers this thread knows besides the registry's (tests only).
    static EXTRA_FAMILIES: RefCell<Vec<&'static Family>> = const { RefCell::new(Vec::new()) };
}

/// Runs `body` with the helpers of `families` known on this thread besides the registry's (the
/// harness's own tests declare a test family; a family test never needs it).
pub fn with_families<R>(families: &[&'static Family], body: impl FnOnce() -> R) -> R {
    struct Reset(Vec<&'static Family>);
    impl Drop for Reset {
        fn drop(&mut self) {
            let old = std::mem::take(&mut self.0);
            EXTRA_FAMILIES.with(|e| *e.borrow_mut() = old);
        }
    }
    let old = EXTRA_FAMILIES.with(|e| std::mem::replace(&mut *e.borrow_mut(), families.to_vec()));
    let _reset = Reset(old);
    body()
}

thread_local! {
    /// The families of the registry whose helpers and function maps this thread does not see
    /// (tests only; [`hiding_families`]).
    static HIDDEN_FAMILIES: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
}

/// Whether the registry's family `name` is hidden on this thread.
fn hidden(name: &str) -> bool {
    HIDDEN_FAMILIES.with(|h| h.borrow().contains(&name))
}

/// **The counterpart of [`with_families`]**: runs `body` with the helpers and the function maps
/// of the registry's families named `names` unknown to the case language on this thread (the
/// merge of the native family `verso`, 2026-12-08: the harness's own tests assert what a case
/// that names a function no family declares gives, and Verso then declared the functions their
/// real-Lean cases name; hiding the family makes "no family declares it" a state the test sets
/// up). What is hidden is what the harness finds through the registry's tables: the helpers
/// ([`helper`]) and the function maps (the resolution of a name). The natives of a hidden family
/// stay: the shared grammar compiler of the crate resolves them, not the harness. A name that
/// is no family of [`registry::FAMILIES`] is a panic (a misspelt name would hide nothing).
pub fn hiding_families<R>(names: &[&'static str], body: impl FnOnce() -> R) -> R {
    for name in names {
        assert!(
            registry::FAMILIES.iter().any(|f| f.name == *name),
            "hiding_families: {name} is no family of the registry"
        );
    }
    struct Reset(Vec<&'static str>);
    impl Drop for Reset {
        fn drop(&mut self) {
            let old = std::mem::take(&mut self.0);
            HIDDEN_FAMILIES.with(|h| *h.borrow_mut() = old);
        }
    }
    let old = HIDDEN_FAMILIES.with(|h| std::mem::replace(&mut *h.borrow_mut(), names.to_vec()));
    let _reset = Reset(old);
    body()
}

/// The registry's helper `full` among the families this thread sees ([`hiding_families`]).
fn registry_helper(full: &str) -> Option<&'static HelperDef> {
    registry::helpers()
        .find(|(family, d)| d.name == full && !hidden(family))
        .map(|(_, d)| d)
}

/// Whether `full` is a ported function map of a family this thread sees.
fn registry_fn_map_ported(full: &str) -> bool {
    registry::FAMILIES
        .iter()
        .filter(|f| !hidden(f.name))
        .flat_map(|f| f.fn_maps.iter())
        .any(|def| def.id == full && def.func.is_some())
}

/// **The functions of Lean's parser library that a case applies directly** (the merge of the
/// native family `verso`, the shared edit requests of its steps V1a-V5): `ParserFn`-level
/// functions of `Lean/Parser/Basic.lean` and `Lean/Parser/Types.lean` that are no constant of
/// the grammar data and no function of the token reader ([`BUILTINS`]), each built from the
/// engine's own port of the same Lean function. Lean's default arguments are filled as Lean
/// elaborates them (`rawIdentFn (includeWhitespace := true)`, `tokenFn (expected := [])`).
/// Found by the Verso oracle authors' cases (about 350 of `verso/AV1a` alone), which the
/// Verso track replayed through a test-only stand-in until this merge.
pub static LEAN_PARSER_LIBRARY: Family = Family {
    name: "lean-parser-library",
    natives: &[],
    fn_maps: &[],
    helpers: &[
        HelperDef {
            name: "Lean.Parser.andthenFn",
            lean: "Lean/Parser/Basic.lean:90 (andthenFn)",
            build: |a| Ok(fn_value(andthen_fn(a.p(0)?, a.p(1)?))),
        },
        HelperDef {
            name: "Lean.Parser.orelseFn",
            lean: "Lean/Parser/Basic.lean:266 (orelseFn)",
            build: |a| Ok(fn_value(orelse_fn(a.p(0)?, a.p(1)?))),
        },
        HelperDef {
            name: "Lean.Parser.nodeFn",
            lean: "Lean/Parser/Basic.lean:116 (nodeFn)",
            build: |a| Ok(fn_value(node_fn(a.n(0)?, a.p(1)?))),
        },
        HelperDef {
            name: "Lean.Parser.identFn",
            lean: "Lean/Parser/Basic.lean:1298 (identFn)",
            build: |_| Ok(fn_value(Arc::new(ident_fn))),
        },
        HelperDef {
            name: "Lean.Parser.rawIdentFn",
            lean: "Lean/Parser/Basic.lean:1086 (rawIdentFn (includeWhitespace := true))",
            build: |a| {
                let include = if a.is_empty() { true } else { a.b(0)? };
                Ok(fn_value(Arc::new(move |c: &_, s: &mut _| {
                    raw_ident_fn(include, c, s)
                })))
            },
        },
        HelperDef {
            name: "Lean.Parser.whitespace",
            lean: "Lean/Parser/Basic.lean (whitespace)",
            build: |_| Ok(fn_value(Arc::new(whitespace))),
        },
        HelperDef {
            name: "Lean.Parser.notFollowedByFn",
            lean: "Lean/Parser/Basic.lean (notFollowedByFn)",
            build: |a| Ok(fn_value(not_followed_by_fn(a.p(0)?, a.s(1)?))),
        },
        HelperDef {
            name: "Lean.Parser.errorFn",
            lean: "Lean/Parser/Basic.lean (errorFn)",
            build: |a| Ok(fn_value(error_fn(a.s(0)?))),
        },
        HelperDef {
            name: "Lean.Parser.tokenFn",
            lean: "Lean/Parser/Basic.lean (tokenFn (expected : List String := []))",
            build: |a| {
                let expected: Vec<String> = if a.is_empty() {
                    Vec::new()
                } else {
                    a.list(0)?
                        .iter()
                        .map(|v| v.as_str().map(str::to_owned))
                        .collect::<Result<_, _>>()?
                };
                Ok(fn_value(Arc::new(move |c: &_, s: &mut _| {
                    token_fn(&expected, c, s)
                })))
            },
        },
        HelperDef {
            name: "Lean.Parser.symbolFn",
            lean: "Lean/Parser/Basic.lean (symbolFn)",
            build: |a| Ok(fn_value(symbol_fn(a.s(0)?))),
        },
    ],
};

/// A row of [`PRELUDE_KINDS`]: Lean's full name, its line, the crate's constant.
pub type PreludeKind = (&'static str, &'static str, fn() -> &'static Name);

/// **The node kinds of Lean's prelude** (`Init/Prelude.lean:5259-5328`, each `abbrev
/// <x>Kind : SyntaxNodeKind := `<name>` in the namespace `Lean`): constants a case names as
/// Lean writes them (`nodeFn nullKind p` under `open Lean`, the case `av2-vcb-top-emptynull`
/// of the native family `verso`; until the rest of its merge, 2026-12-08, the case was
/// "no port" by `nullKind`). Each value is the crate's own constant of
/// [`oxilean_syntax::syntax::kinds`], so the trees the replay prints carry the kind Lean's do.
pub static PRELUDE_KINDS: &[PreludeKind] = &[
    ("Lean.choiceKind", "Init/Prelude.lean:5259", kinds::choice),
    ("Lean.nullKind", "Init/Prelude.lean:5267", kinds::null),
    ("Lean.groupKind", "Init/Prelude.lean:5273", kinds::group),
    ("Lean.identKind", "Init/Prelude.lean:5281", kinds::ident),
    ("Lean.strLitKind", "Init/Prelude.lean:5284", kinds::str_lit),
    (
        "Lean.charLitKind",
        "Init/Prelude.lean:5287",
        kinds::char_lit,
    ),
    ("Lean.numLitKind", "Init/Prelude.lean:5290", kinds::num_lit),
    ("Lean.hexnumKind", "Init/Prelude.lean:5298", kinds::hexnum),
    (
        "Lean.scientificLitKind",
        "Init/Prelude.lean:5301",
        kinds::scientific_lit,
    ),
    (
        "Lean.nameLitKind",
        "Init/Prelude.lean:5304",
        kinds::name_lit,
    ),
    (
        "Lean.fieldIdxKind",
        "Init/Prelude.lean:5307",
        kinds::field_idx,
    ),
    (
        "Lean.hygieneInfoKind",
        "Init/Prelude.lean:5317",
        kinds::hygiene_info,
    ),
    (
        "Lean.interpolatedStrLitKind",
        "Init/Prelude.lean:5323",
        kinds::interpolated_str_lit,
    ),
    (
        "Lean.interpolatedStrKind",
        "Init/Prelude.lean:5328",
        kinds::interpolated_str,
    ),
];

/// The node kind of Lean's prelude named `full` ([`PRELUDE_KINDS`]).
pub fn prelude_kind(full: &str) -> Option<&'static Name> {
    PRELUDE_KINDS
        .iter()
        .find(|(n, _, _)| *n == full)
        .map(|(_, _, k)| k())
}

/// The helper `full` (`Name.toString` form): the registry's, a function of Lean's parser
/// library ([`LEAN_PARSER_LIBRARY`]), or one of this thread's extra families (a family hidden on
/// this thread by [`hiding_families`] is not looked at).
pub fn helper(full: &str) -> Option<&'static HelperDef> {
    registry_helper(full)
        .or_else(|| registry::helper_among(&[&LEAN_PARSER_LIBRARY], full))
        .or_else(|| EXTRA_FAMILIES.with(|e| registry::helper_among(&e.borrow(), full)))
}

/// The prefix of a mangled private name.
pub const PRIVATE_PREFIX: &str = "_private.";

/// The private names of a case expression and the two texts made from it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Privates {
    /// The expression with every ascription `(name : T)` replaced by `name` (what the Rust side
    /// reads).
    pub rust_text: String,
    /// The expression with every private name (ascribed or not) replaced by `priv<k>` (what the
    /// Lean program evaluates; `priv<k>` is bound by `evalConst`).
    pub lean_text: String,
    /// The private names by `k`, each with its ascribed type (when written).
    pub names: Vec<(String, Option<String>)>,
}

fn word_char(c: char) -> bool {
    !(c.is_whitespace()
        || matches!(
            c,
            '(' | ')' | '[' | ']' | ',' | '⟨' | '⟩' | '"' | '\'' | '{' | '}' | ':'
        ))
}

thread_local! {
    /// The planted fault of the name reader (S0e): a quote ends a name again, as before S0e.
    /// Switched on by the reader's own test only, on its own thread.
    pub static NAMES_END_AT_A_QUOTE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether a guillemet starts a component that is read whole (not under the planted fault
/// [`engine_expr::GUILLEMETS_ARE_PLAIN`]).
fn guillemet_starts(c: char) -> bool {
    c == '«' && !engine_expr::GUILLEMETS_ARE_PLAIN.with(std::cell::Cell::get)
}

/// The end of the guillemet component that starts at `at` (after its closing guillemet, or the
/// end of the text).
fn guillemet_end(chars: &[char], at: usize) -> usize {
    let mut j = at + 1;
    while j < chars.len() && chars[j] != '»' {
        j += 1;
    }
    (j + 1).min(chars.len())
}

/// Whether the quote at `at` continues an identifier (Lean's `isIdRest`, which holds `'`: a
/// quote after an identifier character belongs to the identifier, as in Lean's tokenizer; a
/// quote anywhere else starts a character literal). `literal_end` is the position after the
/// last literal: its closing quote is no identifier character.
fn quote_continues(chars: &[char], at: usize, literal_end: usize) -> bool {
    at > 0
        && at != literal_end
        && is_id_rest(chars[at - 1])
        && !NAMES_END_AT_A_QUOTE.with(std::cell::Cell::get)
}

/// The end of the name that starts at `at`: word characters, quotes that continue an
/// identifier, and guillemet components whole.
fn name_end(chars: &[char], at: usize) -> usize {
    let mut j = at;
    while j < chars.len() {
        if guillemet_starts(chars[j]) {
            j = guillemet_end(chars, j);
        } else if word_char(chars[j])
            || (chars[j] == '\'' && j > at && quote_continues(chars, j, usize::MAX))
        {
            j += 1;
        } else {
            break;
        }
    }
    j
}

/// Finds the private names of a case expression (outside string and character literals).
pub fn privates(text: &str) -> Result<Privates, String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Privates::default();
    let mut i = 0;
    // The position after the last literal copied (its closing quote starts no identifier).
    let mut literal_end = usize::MAX;
    let index_of = |names: &mut Vec<(String, Option<String>)>,
                    name: &str,
                    ty: Option<String>|
     -> Result<usize, String> {
        if let Some(k) = names.iter().position(|(n, _)| n == name) {
            match (&names[k].1, ty) {
                (Some(a), Some(b)) if *a != b => {
                    return Err(format!("{name} ascribed two types: {a} and {b}"))
                }
                (None, Some(b)) => names[k].1 = Some(b),
                _ => {}
            }
            return Ok(k);
        }
        names.push((name.to_owned(), ty));
        Ok(names.len() - 1)
    };
    let starts_private = |at: usize| -> bool {
        let rest: String = chars[at..].iter().take(PRIVATE_PREFIX.len()).collect();
        rest == PRIVATE_PREFIX && (at == 0 || !word_char(chars[at - 1]))
    };
    let read_word = |at: usize| -> (String, usize) {
        let j = name_end(&chars, at);
        (chars[at..j].iter().collect(), j)
    };
    let skip_ws = |mut j: usize| -> usize {
        while j < chars.len() && chars[j].is_whitespace() {
            j += 1;
        }
        j
    };
    while i < chars.len() {
        let c = chars[i];
        // A component in guillemets is copied whole (a quote or a bracket inside is its text).
        if guillemet_starts(c) {
            let end = guillemet_end(&chars, i);
            let piece: String = chars[i..end].iter().collect();
            out.rust_text.push_str(&piece);
            out.lean_text.push_str(&piece);
            i = end;
            continue;
        }
        // A quote after an identifier character continues the identifier (`atomicFn'`).
        if c == '\'' && quote_continues(&chars, i, literal_end) {
            out.rust_text.push(c);
            out.lean_text.push(c);
            i += 1;
            continue;
        }
        // Literals are copied as they are.
        if c == '"' || c == '\'' {
            let mut j = i + 1;
            while j < chars.len() && chars[j] != c {
                if chars[j] == '\\' {
                    j += 1;
                }
                j += 1;
            }
            let end = (j + 1).min(chars.len());
            let lit: String = chars[i..end].iter().collect();
            out.rust_text.push_str(&lit);
            out.lean_text.push_str(&lit);
            i = end;
            literal_end = end;
            continue;
        }
        // An ascription `( _private.… : T )`.
        if c == '(' {
            let j = skip_ws(i + 1);
            if j < chars.len() && starts_private(j) {
                let (name, after) = read_word(j);
                let colon = skip_ws(after);
                if colon < chars.len() && chars[colon] == ':' {
                    let mut depth = 0usize;
                    let mut k = colon + 1;
                    while k < chars.len() && !(chars[k] == ')' && depth == 0) {
                        match chars[k] {
                            '(' => depth += 1,
                            ')' => depth -= 1,
                            _ => {}
                        }
                        k += 1;
                    }
                    if k == chars.len() {
                        return Err(format!("unclosed ascription of {name} in {text:?}"));
                    }
                    let ty: String = chars[colon + 1..k].iter().collect::<String>();
                    let ty = ty.trim().to_owned();
                    if ty.is_empty() {
                        return Err(format!("empty type in the ascription of {name}"));
                    }
                    let n = index_of(&mut out.names, &name, Some(ty))?;
                    out.rust_text.push_str(&name);
                    out.lean_text.push_str(&format!("priv{n}"));
                    i = k + 1;
                    continue;
                }
            }
        }
        if starts_private(i) {
            let (name, after) = read_word(i);
            let n = index_of(&mut out.names, &name, None)?;
            out.rust_text.push_str(&name);
            out.lean_text.push_str(&format!("priv{n}"));
            i = after;
            continue;
        }
        out.rust_text.push(c);
        out.lean_text.push(c);
        i += 1;
    }
    Ok(out)
}

/// Lean's candidates for an identifier under `open Lean Parser`, in the order root, `Lean`,
/// `Lean.Parser` (a mangled private name and `_root_.x` have one candidate).
pub fn candidates(x: &str) -> Vec<String> {
    if let Some(rest) = x.strip_prefix("_root_.") {
        return vec![rest.to_owned()];
    }
    if x.starts_with(PRIVATE_PREFIX) {
        return vec![x.to_owned()];
    }
    vec![
        x.to_owned(),
        format!("Lean.{x}"),
        format!("Lean.Parser.{x}"),
    ]
}

/// How a full name exists on the Rust side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Found {
    /// A function of the token reader ([`BUILTINS`]).
    Builtin,
    /// A native function or function map of the engine (a `ParserFn`-level value).
    NativeFn,
    /// A constant the compiler evaluates (record or registry native).
    Const,
    /// A helper of the registry (a Lean function that is no constant of the grammar data).
    Helper,
    /// A character mapping record of the grammar data (`mapping` records).
    Mapping,
    /// The projection `p.fn` of a parser constant `p` (its `ParserFn`).
    FnOf,
    /// A node kind of Lean's prelude ([`PRELUDE_KINDS`]).
    Kind,
}

fn found(compiler: &EngineCompiler, full: &str) -> Result<Option<Found>, String> {
    let base = found_base(compiler, full)?;
    match (base, helper(full)) {
        (Some(how), Some(_)) => Err(format!(
            "{full}: a helper of the registry and {} (two answers for one name)",
            match how {
                Found::Builtin => "a function of the token reader",
                Found::NativeFn => "a native function of the engine",
                Found::Const | Found::Helper => "a constant the compiler answers for",
                Found::Mapping => "a character mapping of the grammar data",
                Found::FnOf => "the function of a parser constant",
                Found::Kind => "a node kind of Lean's prelude",
            }
        )),
        (None, Some(_)) => Ok(Some(Found::Helper)),
        (base, None) => Ok(base),
    }
}

/// How `full` exists without the helpers.
fn found_base(compiler: &EngineCompiler, full: &str) -> Result<Option<Found>, String> {
    if let Some(bare) = full.strip_prefix("Lean.Parser.") {
        if BUILTINS.iter().any(|(n, _)| *n == bare) {
            return Ok(Some(Found::Builtin));
        }
    }
    if prelude_kind(full).is_some() {
        return Ok(Some(Found::Kind));
    }
    // A function map of a native family is declared in the registry (`FnMapDef`), not in the
    // grammar's own table: it exists as well once its family ports it (found by the interp
    // track, 2026-12-08: without this every `withFn interpolatedStrFn …` case counted as
    // unported). A map declared without a port (`func: None`) has no port on the Rust side: its
    // cases stay `Unported` by its name (the merge of interp, 2026-12-08: accepting every
    // declared map made Verso's `atomicFn'` resolve and then fail as an unknown constant).
    if native_function(full).is_some()
        || parser_fn_map_function(full).is_some()
        || registry_fn_map_ported(full)
    {
        return Ok(Some(Found::NativeFn));
    }
    let name = Name::from_display(full).map_err(|e| format!("{full}: {e:?}"))?;
    // A `mapping` record (Mathlib's `Mapping.superscript` / `.subscript`): the value the
    // compiler's own `mapping` node gives (the merge of the family `script`; before it these
    // cases counted as unported, 53 of `script/AP1`).
    if compiler.source().mapping(&name).is_some() {
        return Ok(Some(Found::Mapping));
    }
    match compiler.eval_const(&name) {
        Err(CompileError::UnknownConstant(_)) => {}
        _ => return Ok(Some(Found::Const)),
    }
    // The projection `p.fn` of a parser constant (`Parser.fn`, `Lean/Parser/Types.lean`): the
    // merge of the native family `verso` (53 cases of `verso/AV5` name
    // `Lean.Doc.Parser.metadataContents.fn`).
    if let Some(base) = full.strip_suffix(".fn") {
        if let Ok(base) = Name::from_display(base) {
            if matches!(compiler.eval_const(&base), Ok(Value::Parser(_))) {
                return Ok(Some(Found::FnOf));
            }
        }
    }
    Ok(None)
}

/// The full name an identifier resolves to, with how it exists; `None` when no candidate
/// exists.
fn resolve(compiler: &EngineCompiler, x: &str) -> Result<Option<(String, Found)>, String> {
    let mut hits = Vec::new();
    for full in candidates(x) {
        if let Some(how) = found(compiler, &full)? {
            hits.push((full, how));
        }
    }
    match hits.len() {
        0 => Ok(None),
        1 => Ok(hits.pop()),
        _ => Err(format!(
            "{x} is ambiguous under `open Lean Parser`: {:?} (write the full name)",
            hits.iter().map(|(n, _)| n).collect::<Vec<_>>()
        )),
    }
}

/// The resolved full name of `x` (for messages and tests).
pub fn resolve_name(compiler: &EngineCompiler, x: &str) -> Result<Option<String>, String> {
    Ok(resolve(compiler, x)?.map(|(n, _)| n))
}

/// Why a case expression does not evaluate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EvalError {
    /// The constant (as written) resolves to nothing on the Rust side: no record, no native, no
    /// port yet.
    NoPort(String),
    /// Any other error.
    Other(String),
}

impl From<String> for EvalError {
    fn from(e: String) -> EvalError {
        EvalError::Other(e)
    }
}

impl std::fmt::Display for EvalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EvalError::NoPort(x) => write!(
                f,
                "{x} has no port on the Rust side (candidates {:?})",
                candidates(x)
            ),
            EvalError::Other(e) => f.write_str(e),
        }
    }
}

/// Evaluates a case expression (the text of the `expr` field).
pub fn eval_text(compiler: &EngineCompiler, text: &str) -> Result<Value<Parser>, EvalError> {
    let privates = privates(text)?;
    let expr = engine_expr::parse(&privates.rust_text)?;
    eval(compiler, &expr)
}

/// Evaluates a parsed case expression.
pub fn eval(compiler: &EngineCompiler, e: &Expr) -> Result<Value<Parser>, EvalError> {
    match e {
        Expr::Ident(x) => ident(compiler, x, &[]),
        Expr::App(head, args) => match &**head {
            // The engine's special forms: the parser arguments are evaluated here (full
            // names, natives and helpers work inside them); the context function and the
            // function of the token reader are the engine's.
            Expr::Ident(h) if h == "adaptCacheableContext" => {
                let [f, p] = args.as_slice() else {
                    return Err(EvalError::Other(
                        "adaptCacheableContext takes 2 arguments".to_owned(),
                    ));
                };
                Ok(engine_expr::adapt_form(f, eval(compiler, p)?)?)
            }
            Expr::Ident(h) if h == "withTokenAdded" => {
                let [Expr::Str(tk), p] = args.as_slice() else {
                    return Err(EvalError::Other(
                        "withTokenAdded takes a string and a parser".to_owned(),
                    ));
                };
                Ok(engine_expr::token_added_form(tk, eval(compiler, p)?)?)
            }
            Expr::Ident(h) if BUILTINS.iter().any(|(n, _)| n == h) => {
                let args: Vec<Value<Parser>> = args
                    .iter()
                    .map(|a| eval(compiler, a))
                    .collect::<Result<_, _>>()?;
                Ok(engine_expr::builtin_applied(h, &args)?)
            }
            Expr::Ident(h) => {
                if resolve(compiler, h)?.is_none() {
                    // A constant without a port: its arguments still evaluate (the value forms
                    // are checked), then it names itself.
                    for a in args {
                        match eval(compiler, a) {
                            Ok(_) | Err(EvalError::NoPort(_)) => {}
                            Err(other) => return Err(other),
                        }
                    }
                    return Err(EvalError::NoPort(h.clone()));
                }
                let args: Vec<Value<Parser>> = args
                    .iter()
                    .map(|a| eval(compiler, a))
                    .collect::<Result<_, _>>()?;
                ident(compiler, h, &args)
            }
            other => Err(EvalError::Other(format!("cannot apply {other:?}"))),
        },
        Expr::Struct(_)
        | Expr::Opt(_)
        | Expr::List { .. }
        | Expr::Ctor(..)
        | Expr::Anon(_)
        | Expr::Ascribed(..) => engine_expr::structure_value(e, &|x| eval(compiler, x)),
        literal => Ok(engine_expr::eval(compiler, literal)?),
    }
}

fn ident(
    compiler: &EngineCompiler,
    x: &str,
    args: &[Value<Parser>],
) -> Result<Value<Parser>, EvalError> {
    let Some((full, how)) = resolve(compiler, x)? else {
        if args.is_empty() {
            // Character predicates and the context functions of the engine; any other name
            // has no port.
            return engine_expr::eval(compiler, &Expr::Ident(x.to_owned()))
                .map_err(|_| EvalError::NoPort(x.to_owned()));
        }
        return Err(EvalError::NoPort(x.to_owned()));
    };
    match how {
        Found::Helper => {
            let name = Name::from_display(&full).map_err(|e| format!("{full}: {e:?}"))?;
            let def = helper(&full).ok_or_else(|| format!("{full}: the helper is gone"))?;
            let sink = RefCell::new(Vec::new());
            let value = (def.build)(&FnArgs::with_stderr(&name, args, &sink))
                .map_err(|e| EvalError::Other(format!("{full}: {e}")));
            HELPER_STDERR.with(|e| e.borrow_mut().extend(sink.into_inner()));
            value
        }
        Found::Mapping if args.is_empty() => {
            let name = Name::from_display(&full).map_err(|e| format!("{full}: {e:?}"))?;
            compiler
                .source()
                .mapping(&name)
                .map(Value::Mapping)
                .ok_or_else(|| EvalError::Other(format!("{full}: the mapping is gone")))
        }
        Found::Mapping => Err(EvalError::Other(format!(
            "{full} is a character mapping, not a function"
        ))),
        Found::Builtin => Err(EvalError::Other(format!("{full} takes arguments"))),
        Found::Kind if args.is_empty() => prelude_kind(&full)
            .map(|k| Value::Name(k.clone()))
            .ok_or_else(|| EvalError::Other(format!("{full}: the kind is gone"))),
        Found::Kind => Err(EvalError::Other(format!(
            "{full} is a node kind, not a function"
        ))),
        Found::FnOf if args.is_empty() => {
            let base = full.strip_suffix(".fn").unwrap_or(&full);
            let name = Name::from_display(base).map_err(|e| format!("{base}: {e:?}"))?;
            match compiler.eval_const(&name) {
                Ok(Value::Parser(p)) => Ok(fn_value(p.func.clone())),
                Ok(other) => Err(EvalError::Other(format!("{base} is no parser: {other:?}"))),
                Err(e) => Err(EvalError::Other(format!("{base}: {e}"))),
            }
        }
        Found::FnOf => Err(EvalError::Other(format!(
            "{full} is a parser function; the case language applies it to no argument"
        ))),
        Found::NativeFn if args.is_empty() => Ok(Value::NativeFn(Arc::from(full.as_str()))),
        // A function map (`ParserFn → ParserFn`) of the engine (`atomicFn`, `manyFn`, …) or a
        // ported one of a native family (Verso's `atomicFn'`, `withPositionHere`, …) applied to
        // its parser argument, as Lean applies it (the merge of the native family `verso`; before
        // it the name resolved and then failed as an unknown constant).
        Found::NativeFn if parser_fn_map(&full).is_some() => {
            let f = parser_fn_map(&full).ok_or_else(|| format!("{full}: the map is gone"))?;
            match args {
                [Value::Parser(p)] => Ok(fn_value(f(p.func.clone()))),
                _ => Err(EvalError::Other(format!(
                    "{full} takes one parser function, found {args:?}"
                ))),
            }
        }
        Found::NativeFn | Found::Const => {
            let name = Name::from_display(&full).map_err(|e| format!("{full}: {e:?}"))?;
            let value = compiler
                .eval_const(&name)
                .map_err(|e| format!("{full}: {e}"))?;
            let filled =
                with_defaults(compiler, &name, args).map_err(|e| format!("{full}: {e}"))?;
            let args = filled.as_deref().unwrap_or(args);
            if args.is_empty() {
                return Ok(value);
            }
            match value {
                Value::Fn(f) => f(args).map_err(|e| EvalError::Other(format!("{full}: {e}"))),
                other => Err(EvalError::Other(format!(
                    "{full} is not a function: {other:?}"
                ))),
            }
        }
    }
}

/// **Lean's default arguments** (the merge of the native family `html`, its shared edit request
/// 1): Lean elaborates `f a` for `f (x : A) (y : B := d)` as `f a d`, the case language
/// applies a constant to the arguments written. For a constant of the toolchain whose
/// signature (`data/core.signatures.jsonl`, dumped from real Lean: every parameter with its
/// default, the earlier parameters as `param` leaves) has explicit parameters after the
/// written ones and a default for each of them, the defaults are evaluated in order with the
/// arguments before them (the compiler's [`GrammarCompiler::eval_expr`]) and appended: the
/// arguments Lean passes. `None` when nothing is filled: every parameter written, a parameter
/// without a walked default (Lean then reports the missing argument or makes a function, as
/// the value without them is), or a signature with an implicit or proof parameter (whose
/// arguments the case language does not write); a constant of the Mathlib layer has no
/// defaults in its record (`sig_of_def_record`). Found by step H1: `rawSymbol "<"` is
/// `rawSymbol "<" false ["'<'"]` (`Lean/Data/Html/Syntax.lean:149`, 128 of the author's cases).
fn with_defaults(
    compiler: &EngineCompiler,
    name: &Name,
    args: &[Value<Parser>],
) -> Result<Option<Vec<Value<Parser>>>, CompileError> {
    let Some(ConstInfo::Parser(sig)) = core_const_info(name) else {
        return Ok(None);
    };
    if args.len() >= sig.params.len()
        || sig
            .params
            .iter()
            .any(|p| p.proof || !matches!(p.binder, Binder::Default))
    {
        return Ok(None);
    }
    let mut out = args.to_vec();
    for p in &sig.params[args.len()..] {
        let Some(ParamDefault::Value(tree)) = &p.default else {
            return Ok(None);
        };
        let value = compiler.eval_expr(tree, &out)?;
        out.push(value);
    }
    Ok(Some(out))
}
