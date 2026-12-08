//! The names verdict: what a name the elaborator does not find is (section 2.4 of the design).
//!
//! For a name `x` that is no local and no constant of OxiLean's environment, in this order:
//!
//! - the head of a notation OxiLean's prelude does not define (`+`, `≤`): the named outcome of
//!   the notation;
//! - a. `x` is a word of Lean's token table (`mutual`, `deriving`, `termination_by`, `where`):
//!   Lean never reads it as a name, so the text around it was misread by OxiLean's parser;
//! - b. `x` is the declaration being elaborated (or one of its `mutual` group): recursion, which
//!   OxiLean does not elaborate;
//! - c. a declaration of this file that OxiLean did not elaborate is `x`, or the longest dotted
//!   prefix of `x` (`o.x` when `o` is such a declaration; `Point.mk` when the structure `Point`
//!   is), looked up by full name: `x` itself, then `ns.x` for each namespace in force (the
//!   current namespace and its prefixes, the opened namespaces). The gap answers the line of its
//!   own command;
//! - an `export` alias of Lean's `Init` (`data/lean_aliases.txt`: `some`, `max`, `toString`),
//!   directly or through a namespace in force, whose target OxiLean's environment lacks: the
//!   named outcome of a library constant;
//! - d. Lean's library has it: `x` or `ns.x` for a namespace `ns` in force (the prefixes of the
//!   current namespace, the namespaces opened by `open` and `open … in`, the prefixes of the
//!   declaration's own name) is a constant of Lean's `Init`, of OxiLean's environment (reached
//!   through `open`, which OxiLean does not resolve), or `base.suffix` with `base` one of those
//!   and `suffix` a generated or reserved suffix (`Nat.succ.inj`, `Nat.add.eq_1`);
//! - g. a reading guard of [`super::VerdictCx`] is set;
//! - h. otherwise Lean's own error, certified: "Unknown identifier `x`" (or "Unknown constant
//!   `x`" for a dotted name whose prefix names a constant).
//!
//! Over-approximation in d only loses a true error (a typo that ends in a generated suffix on a
//! real base is a named outcome); it never accuses.

use super::{certify_unknown_name, Limit, LimitKind, UserError};
use crate::elaborate::missing_core::{
    file_gap_entry, lean_library_has, notation_of_head, unsupported_notation,
};
use crate::elaborate::ElabError;
use oxilean_kernel::{Environment, Name};
use std::sync::OnceLock;

/// The table of generated and reserved suffixes (`data/generated_suffixes.txt`, read by
/// `data/front_code.py` too).
const GENERATED_SUFFIXES: &str = include_str!("../../data/generated_suffixes.txt");

/// The rows of the suffix table (`eq_N`: `N` stands for one or more digits).
pub fn generated_suffixes() -> &'static [String] {
    static ROWS: OnceLock<Vec<String>> = OnceLock::new();
    ROWS.get_or_init(|| {
        GENERATED_SUFFIXES
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(str::to_string)
            .collect()
    })
}

/// Whether `component` (the last component of a name) is a generated or reserved suffix.
pub fn is_generated_suffix(component: &str) -> bool {
    generated_suffixes()
        .iter()
        .any(|row| match row.strip_suffix("_N") {
            Some(stem) => component
                .strip_prefix(stem)
                .and_then(|rest| rest.strip_prefix('_'))
                .is_some_and(|digits| {
                    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
                }),
            None => component == row,
        })
}

/// Whether `word` is a word of Lean's token table (a keyword: Lean never reads it as a name).
pub fn is_lean_keyword(word: &str) -> bool {
    !word.contains('.')
        && word.chars().next().is_some_and(char::is_alphabetic)
        && oxilean_parse::tokens::lean_table::lean_token(word).is_some()
}

/// Whether Lean's library (or OxiLean's environment, reached through a namespace) has `name`,
/// directly or as a generated or reserved name of a constant it has.
fn library_or_env_has(env: &Environment, name: &str) -> bool {
    if lean_library_has(name) || env.contains(&Name::str(name)) {
        return true;
    }
    match name.rsplit_once('.') {
        Some((base, last)) if is_generated_suffix(last) => {
            lean_library_has(base) || env.contains(&Name::str(base))
        }
        _ => false,
    }
}

/// The namespaces a name is looked up in, besides the root: the prefixes of the current
/// namespace, the opened namespaces, the prefixes of the declaration's own names.
fn namespaces_in_force() -> Vec<String> {
    let cx = super::current();
    let mut out: Vec<String> = Vec::new();
    let push_prefixes = |full: &str, out: &mut Vec<String>| {
        let parts: Vec<&str> = full.split('.').collect();
        for k in (1..=parts.len()).rev() {
            let p = parts[..k].join(".");
            if !p.is_empty() && !out.contains(&p) {
                out.push(p);
            }
        }
    };
    if let Some(ns) = &cx.namespace {
        push_prefixes(ns, &mut out);
    }
    for ns in &cx.opened {
        if !out.contains(ns) {
            out.push(ns.clone());
        }
    }
    for d in &cx.decl_names {
        if let Some((prefix, _)) = d.rsplit_once('.') {
            push_prefixes(prefix, &mut out);
        }
    }
    out
}

/// The candidate of Lean's library or of OxiLean's environment that `name` resolves to through
/// the namespaces in force, if any.
pub fn library_candidate(env: &Environment, name: &str) -> Option<String> {
    if library_or_env_has(env, name) {
        return Some(name.to_string());
    }
    namespaces_in_force()
        .into_iter()
        .map(|ns| format!("{ns}.{name}"))
        .find(|c| library_or_env_has(env, c))
}

/// The declaration of this file OxiLean did not elaborate that `name` refers to, with its own
/// line (rule c): `name` as a full name, then through each namespace in force.
pub fn gap_through_namespaces(name: &str) -> Option<(String, usize)> {
    let name = name.strip_prefix("_root_.").unwrap_or(name);
    file_gap_entry(name).or_else(|| {
        namespaces_in_force()
            .into_iter()
            .find_map(|ns| file_gap_entry(&format!("{ns}.{name}")))
    })
}

/// The named outcome of a use of `name` when it refers to a declaration of this file that
/// OxiLean did not elaborate (rule c).
pub fn gap_use(name: &str) -> Option<Limit> {
    gap_through_namespaces(name).map(|(gap, line)| {
        Limit::new(
            LimitKind::FileGap,
            format!("uses `{gap}` (line {line}), which OxiLean did not elaborate"),
        )
    })
}

/// The declaration being elaborated (or of its group) that `name` refers to, if any.
fn own_declaration(name: &str) -> Option<String> {
    let cx = super::current();
    cx.decl_names
        .iter()
        .find(|d| {
            d.as_str() == name || d.rsplit('.').next() == Some(name) || {
                // `Foo.spin` inside `namespace Foo` for the declaration `spin`.
                cx.namespace
                    .as_deref()
                    .is_some_and(|ns| format!("{ns}.{name}") == d.as_str())
            }
        })
        .cloned()
}

/// The named outcome of a name OxiLean could not settle, or `None` when the name is unknown
/// to Lean too (steps a to d of the module documentation).
fn named_outcome(env: &Environment, name: &str) -> Option<Limit> {
    if let Some((symbol, lean_fn)) = notation_of_head(name) {
        return Some(match unsupported_notation(symbol, lean_fn) {
            ElabError::Limit(l) => l,
            ElabError::User(u) => Limit::new(LimitKind::NotElaborated, u.message),
        });
    }
    if is_lean_keyword(name) {
        return Some(Limit::new(
            LimitKind::NotElaborated,
            format!("OxiLean could not read this text (`{name}` is a Lean keyword here)"),
        ));
    }
    if let Some(own) = own_declaration(name) {
        return Some(Limit::new(
            LimitKind::NotElaborated,
            format!(
                "`{name}` refers to the declaration itself (`{own}`): OxiLean does not elaborate \
                 recursion yet"
            ),
        ));
    }
    if let Some(limit) = gap_use(name) {
        return Some(limit);
    }
    if let Some((alias, target)) = alias_candidate(name) {
        if !env.contains(&Name::str(&target)) {
            return Some(absent_limit(&alias, &target));
        }
    }
    if let Some(found) = library_candidate(env, name) {
        let what = if lean_library_has(&found) {
            format!(
                "`{found}` is a constant of Lean's library, which OxiLean does not load (it has \
                 its own prelude only): OxiLean does not elaborate what uses it yet"
            )
        } else if found != name && env.contains(&Name::str(&found)) {
            format!(
                "Lean resolves `{name}` to `{found}` through a namespace in force, and OxiLean \
                 does not resolve names through `open` and namespaces yet"
            )
        } else {
            format!(
                "`{found}` is a name Lean generates for a declaration of its library (or \
                 reserves for it), which OxiLean does not load: OxiLean does not elaborate what \
                 uses it yet"
            )
        };
        return Some(Limit::new(LimitKind::LibraryConstant, what));
    }
    None
}

/// The `export` alias of Lean's `Init` that `name` is, directly or through a namespace in force
/// (`some` is `Option.some`), with its target.
fn alias_candidate(name: &str) -> Option<(String, String)> {
    let table = crate::elaborate::resolve::lean_aliases();
    std::iter::once(name.to_string())
        .chain(
            namespaces_in_force()
                .into_iter()
                .map(|ns| format!("{ns}.{name}")),
        )
        .find_map(|n| {
            table
                .get(&n)
                .and_then(|t| t.first())
                .map(|t| (n.clone(), t.clone()))
        })
}

fn absent_limit(name: &str, target: &str) -> Limit {
    let via = if crate::elaborate::resolve::lean_aliases().contains_key(name) {
        " (an `export` alias of Lean's `Init`)"
    } else {
        ""
    };
    Limit::new(
        LimitKind::LibraryConstant,
        format!(
            "Lean resolves `{name}` to `{target}`{via}, a constant of Lean's library which \
             OxiLean does not load (it has its own prelude only): OxiLean does not elaborate what \
             uses it yet"
        ),
    )
}

/// The named outcome of a name Lean resolves to `target`, a constant OxiLean's environment does
/// not have (S2-01 of round 3: never "unknown").
pub fn absent_target(name: &str, target: &str) -> ElabError {
    ElabError::Limit(absent_limit(name, target))
}

/// The error for a name the elaborator does not find (Lean's "Unknown identifier", when the
/// names verdict certifies it).
pub fn unknown_name(env: &Environment, name: &str) -> ElabError {
    verdict(env, name, "Unknown identifier")
}

/// The error for a dotted name whose prefix names a constant but which names none (Lean's
/// "Unknown constant", when the names verdict certifies it).
pub fn unknown_constant(env: &Environment, name: &str) -> ElabError {
    verdict(env, name, "Unknown constant")
}

fn verdict(env: &Environment, name: &str, head: &str) -> ElabError {
    if let Some(limit) = named_outcome(env, name) {
        return ElabError::Limit(limit);
    }
    match certify_unknown_name() {
        Ok(cert) => ElabError::User(UserError {
            cert,
            message: format!("{head} `{name}`"),
            subject: Some(name.to_string()),
        }),
        Err(limit) => ElabError::Limit(limit),
    }
}
