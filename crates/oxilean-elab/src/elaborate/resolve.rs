//! Lean's global name resolution (`Lean/ResolveName.lean`, `resolveGlobalName`), over OxiLean's
//! environment and the `export` aliases of Lean's `Init` (S2-01 of round 3).
//!
//! For an identifier `id` that is no local, Lean tries, in this order, and stops at the first
//! step that finds something:
//!
//! 1. the namespaces of the current namespace, innermost first (`ns.id` for `ns` = `A.B`, then
//!    `A`): the constant `ns.id`, unless `id` is atomic and `ns.id` is `protected`, together with
//!    the aliases named `ns.id`;
//! 2. a dotted `id` (`_root_.x`, `Nat.succ`) as written, without `_root_`;
//! 3. all of: the constant `id` itself, the names the `open` declarations give it (`open A` gives
//!    `A.id` unless `id` is hidden or `A.id` is protected and `id` atomic; `open A (x)` and
//!    `open A renaming x → y` give only the names they list), and the aliases named `id`;
//! 4. when nothing is found and `id` is dotted, its prefix (`h.1` is the projection `.1` of
//!    `h`): the caller reads the last component as a field.
//!
//! The aliases are Lean's: [`lean_aliases`] is the table dumped from real Lean
//! (`data/lean_aliases.lean`), so `some` is `Option.some`, `max` is `Max.max`, `true` is
//! `Bool.true`. A name Lean resolves to a constant OxiLean's environment lacks is
//! [`Resolution::Absent`]: the caller gives the named outcome, never "unknown". A name that
//! resolves to several constants is [`Resolution::Ambiguous`] (Lean elaborates each and keeps
//! the ones that succeed, which OxiLean does not).

use oxilean_kernel::{Environment, Name};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

/// One `open` declaration in force (Lean's `OpenDecl`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenDecl {
    /// `open A` (`except` empty) or `open A hiding x y`.
    Simple {
        /// The namespace opened.
        namespace: String,
        /// The names left out (`hiding`).
        except: Vec<String>,
    },
    /// `open A (x)` (`x` stands for `A.x`) or `open A renaming x → y` (`y` stands for `A.x`).
    Explicit {
        /// The name written.
        opened: String,
        /// The constant it stands for.
        resolved: String,
    },
}

/// The open declarations an `open` command makes (Lean's `elabOpenDecl`), for each namespace it
/// may name: `open scoped A` opens no names.
pub fn open_decls(
    namespaces: &[String],
    names: &[String],
    hiding: &[String],
    renaming: &[(String, String)],
    scoped: bool,
) -> Vec<OpenDecl> {
    if scoped {
        return Vec::new();
    }
    let mut out = Vec::new();
    for ns in namespaces {
        if !names.is_empty() {
            out.extend(names.iter().map(|x| OpenDecl::Explicit {
                opened: x.clone(),
                resolved: format!("{ns}.{x}"),
            }));
        } else if !renaming.is_empty() {
            out.extend(renaming.iter().map(|(from, to)| OpenDecl::Explicit {
                opened: to.clone(),
                resolved: format!("{ns}.{from}"),
            }));
        } else {
            out.push(OpenDecl::Simple {
                namespace: ns.clone(),
                except: hiding.to_vec(),
            });
        }
    }
    out
}

/// The dump of Lean's `export` aliases (`alias<TAB>target` per line).
const LEAN_ALIASES: &str = include_str!("../../data/lean_aliases.txt");

/// The `export` aliases of Lean's `Init`: alias → targets (an alias may have several).
pub fn lean_aliases() -> &'static BTreeMap<String, Vec<String>> {
    static TABLE: OnceLock<BTreeMap<String, Vec<String>>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for line in LEAN_ALIASES
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        {
            if let Some((alias, target)) = line.split_once('\t') {
                let targets = table.entry(alias.to_string()).or_default();
                if !targets.iter().any(|t| t == target) {
                    targets.push(target.to_string());
                }
            }
        }
        table
    })
}

/// The aliases named `name` (Lean's `getAliases`; the aliases of `Init` are none `protected`).
fn aliases(name: &str) -> Vec<String> {
    lean_aliases().get(name).cloned().unwrap_or_default()
}

thread_local! {
    /// The declarations of the file being elaborated that are `protected`.
    static FILE_PROTECTED: RefCell<BTreeSet<String>> = const { RefCell::new(BTreeSet::new()) };
}

/// Forgets the `protected` declarations of the previous file.
pub fn clear_file_protected() {
    FILE_PROTECTED.with(|s| s.borrow_mut().clear());
}

/// Notes that the declaration `full_name` of this file is `protected`.
pub fn note_file_protected(full_name: &str) {
    FILE_PROTECTED.with(|s| {
        s.borrow_mut().insert(full_name.to_string());
    });
}

/// Whether the constant `name` is `protected` (Lean's `isProtected`): a declaration of this file
/// written `protected`, or a constant of the prelude that is protected in Lean (`Nat.add`).
pub fn is_protected(name: &str) -> bool {
    FILE_PROTECTED.with(|s| s.borrow().contains(name))
        || crate::verdict::prelude_types::lean_is_protected(name)
}

/// The defaults of Lean's options `autoImplicit` and `relaxedAutoImplicit`, dumped from real
/// Lean (`data/lean_auto_implicit.lean`): `(autoImplicit, relaxedAutoImplicit)`.
pub fn lean_auto_implicit_defaults() -> (bool, bool) {
    const DUMP: &str = include_str!("../../data/lean_auto_implicit.txt");
    let value = |option: &str| {
        DUMP.lines()
            .filter_map(|l| l.split_once('\t'))
            .any(|(o, v)| o == option && v.trim() == "true")
    };
    (value("autoImplicit"), value("relaxedAutoImplicit"))
}

/// Whether Lean binds the unknown header identifier `name` as an auto-bound implicit argument
/// under its default options (`Lean/Elab/AutoBound.lean`, `isValidAutoBoundImplicitName`): an
/// atomic name; with `relaxedAutoImplicit` off, only a single letter followed by digits,
/// subscripts, `_` or `'`.
pub fn auto_bound_candidate(name: &str) -> bool {
    let (auto, relaxed) = lean_auto_implicit_defaults();
    if !auto || name.is_empty() || name.contains('.') {
        return false;
    }
    if relaxed {
        return true;
    }
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(oxilean_parse::lean_name::is_id_first)
        && chars.all(|c| {
            c.is_ascii_digit() || matches!(c, '_' | '\'') || ('\u{2080}'..='\u{2089}').contains(&c)
        })
}

/// What a global name resolves to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolution {
    /// One constant of OxiLean's environment.
    Unique(Name),
    /// Several constants (Lean elaborates the term with each).
    Ambiguous(Vec<String>),
    /// Lean resolves the name to `target`, which OxiLean's environment does not have.
    Absent {
        /// The constant Lean resolves the name to.
        target: String,
    },
    /// Nothing: Lean reports the name unknown (or reads a dotted name as a projection).
    Nothing,
}

/// The names Lean's `resolveQualifiedName env ns id` gives (`ns` empty: the root).
fn qualified(env: &Environment, ns: &str, id: &str) -> Vec<String> {
    let full = if ns.is_empty() {
        id.to_string()
    } else {
        format!("{ns}.{id}")
    };
    let atomic = !id.contains('.');
    let mut out = Vec::new();
    if (!atomic || !is_protected(&full)) && env.contains(&Name::str(&full)) {
        out.push(full.clone());
    }
    out.extend(aliases(&full));
    out
}

/// The candidates Lean's `resolveGlobalName` gives for `id` (before the projection fallback),
/// in Lean's order without duplicates. A candidate may be absent from `env` (an alias target).
pub fn candidates(
    env: &Environment,
    namespace: Option<&str>,
    opens: &[OpenDecl],
    id: &str,
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    // 1. The namespaces of the current namespace, innermost first.
    if let Some(ns) = namespace.filter(|n| !n.is_empty()) {
        let parts: Vec<&str> = ns.split('.').collect();
        for k in (1..=parts.len()).rev() {
            let found = qualified(env, &parts[..k].join("."), id);
            if !found.is_empty() {
                return dedup(found);
            }
        }
    }
    // 2. A dotted name as written (`_root_` dropped).
    if id.contains('.') {
        let exact = id.strip_prefix("_root_.").unwrap_or(id);
        if env.contains(&Name::str(exact)) {
            return vec![exact.to_string()];
        }
    }
    // 3. The name itself, the open declarations, the aliases.
    if env.contains(&Name::str(id)) {
        out.push(id.to_string());
    }
    for open in opens {
        match open {
            OpenDecl::Simple { namespace, except } => {
                if !except.iter().any(|x| x == id) {
                    out.extend(qualified(env, namespace, id));
                }
            }
            OpenDecl::Explicit { opened, resolved } => {
                if opened == id {
                    out.push(resolved.clone());
                } else if let Some(rest) = id
                    .strip_prefix(opened.as_str())
                    .and_then(|r| r.strip_prefix('.'))
                {
                    let c = format!("{resolved}.{rest}");
                    if env.contains(&Name::str(&c)) {
                        out.push(c);
                    }
                }
            }
        }
    }
    let mut found = aliases(id);
    found.extend(out);
    dedup(found)
}

fn dedup(names: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for n in names {
        if !out.contains(&n) {
            out.push(n);
        }
    }
    out
}

/// What `id` resolves to in `env` under the namespace and the open declarations in force.
pub fn resolve(
    env: &Environment,
    namespace: Option<&str>,
    opens: &[OpenDecl],
    id: &str,
) -> Resolution {
    let found = candidates(env, namespace, opens, id);
    let present: Vec<&String> = found
        .iter()
        .filter(|c| env.contains(&Name::str(c.as_str())))
        .collect();
    match (found.len(), present.as_slice()) {
        (0, _) => Resolution::Nothing,
        (1, [one]) => Resolution::Unique(Name::str(one.as_str())),
        (1, []) => Resolution::Absent {
            target: found[0].clone(),
        },
        _ => Resolution::Ambiguous(found),
    }
}

/// What `id` resolves to in the command being elaborated (its namespace and open declarations,
/// from [`crate::verdict::current`]).
pub fn resolve_here(env: &Environment, id: &str) -> Resolution {
    let cx = crate::verdict::current();
    let namespace = cx.body_namespace.as_deref().or(cx.namespace.as_deref());
    resolve(env, namespace, &cx.open_decls, id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_alias_table_has_lean_s_exports() {
        let t = lean_aliases();
        for (alias, target) in [
            ("some", "Option.some"),
            ("none", "Option.none"),
            ("max", "Max.max"),
            ("toString", "ToString.toString"),
            ("default", "Inhabited.default"),
            ("isTrue", "Decidable.isTrue"),
            ("true", "Bool.true"),
        ] {
            assert_eq!(
                t.get(alias).map(Vec::as_slice),
                Some([target.to_string()].as_slice()),
                "{alias}"
            );
        }
    }

    #[test]
    fn open_forms_make_lean_s_open_declarations() {
        let ns = vec!["A".to_string()];
        assert_eq!(open_decls(&ns, &[], &[], &[], true), Vec::<OpenDecl>::new());
        assert_eq!(
            open_decls(&ns, &["x".to_string()], &[], &[], false),
            vec![OpenDecl::Explicit {
                opened: "x".into(),
                resolved: "A.x".into()
            }]
        );
        assert_eq!(
            open_decls(&ns, &[], &[], &[("x".into(), "y".into())], false),
            vec![OpenDecl::Explicit {
                opened: "y".into(),
                resolved: "A.x".into()
            }]
        );
        assert_eq!(
            open_decls(&ns, &[], &["x".into()], &[], false),
            vec![OpenDecl::Simple {
                namespace: "A".into(),
                except: vec!["x".into()]
            }]
        );
    }
}
