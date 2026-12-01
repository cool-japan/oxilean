//! **What an `open` inside a command activates**, for the leaf pass (test side).
//!
//! Gold's state does not reflect an `open … in` prefix or a term- or tactic-level `open … in`
//! (`_FORMAT.txt`, `open`): the parser activates the scoped entries of the opened namespaces
//! itself. To read such a command's leaves the token table needs the tokens of those entries.
//!
//! * [`ScopedTokens`]: per namespace, the stored tokens of the `scoped` parser records of the
//!   toolchain, Mathlib and the file's own dump (the file's scoped entries that are not active
//!   yet included); the namespaces per module (`*.namespaces.jsonl`) and the file's own.
//!   A namespace exists for a file when a module whose data the file loads registered it
//!   ([`oxilean_syntax::module::import_modules`] over the import graph of the gold headers),
//!   when the toolchain registered it, or when the file did.
//! * [`opened_namespaces`]: the namespaces named by the open declarations of a tree (the nodes
//!   of the `openDecl` alternatives), every one that occurs anywhere in the command.
//! * [`gold_open_decls`]: gold's `open` strings as open declarations for the library's
//!   `resolve_namespace` (scope first, then the simple open declarations that do not hide the
//!   name, newest first; `_root_` as Lean) over that namespace set.
//!
//! Approximations, stated: the toolchain's namespaces count for every file (the gold headers
//! give no graph of the toolchain's modules, and Mathlib's files import most of it), and the
//! tokens are added for the whole command (Lean adds them where the `open` is). Both can only
//! add tokens; a leaf pass that aligns with them shows they did not change a reading.

use super::dump::{DumpRoot, RawLayer};
use oxilean_syntax::module::ModuleOrder;
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::OpenDecl;
use oxilean_syntax::syntax::Syntax;
use serde::Deserialize;
use std::collections::{BTreeSet, HashMap, HashSet};

#[derive(Deserialize)]
struct NamespacesRecord {
    #[serde(default)]
    module: Option<Name>,
    names: Vec<Name>,
}

/// The namespace records of a dump file: (module, names).
fn read_namespaces(text: &str) -> Vec<(Option<Name>, Vec<Name>)> {
    text.lines()
        .filter(|l| l.contains("\"names\""))
        .filter_map(|l| serde_json::from_str::<NamespacesRecord>(l).ok())
        .map(|r| (r.module, r.names))
        .collect()
}

/// `registerNamespace`: the name and its prefixes.
fn register(out: &mut HashSet<Name>, mut n: Name) {
    while !n.is_anonymous() && out.insert(n.clone()) {
        n = n.get_prefix();
    }
}

/// Scoped tokens per namespace and the namespace set.
#[derive(Clone, Default)]
pub struct ScopedTokens {
    /// Namespace → the stored tokens of its scoped parser records.
    pub by_ns: HashMap<Name, BTreeSet<String>>,
    /// Namespace → the Mathlib-environment modules that registered it.
    pub ns_modules: HashMap<Name, Vec<Name>>,
    /// The toolchain's namespaces.
    pub core: HashSet<Name>,
    /// The file's own namespaces.
    pub own: HashSet<Name>,
}

impl ScopedTokens {
    fn add_layer(&mut self, layer: &RawLayer) {
        for p in layer.parsers.iter().filter(|p| p.scope == "scoped") {
            if let Some(ns) = &p.ns {
                self.by_ns
                    .entry(ns.clone())
                    .or_default()
                    .extend(p.tokens.iter().cloned());
            }
        }
    }

    /// The toolchain's and Mathlib's.
    pub fn of_environment(dump: &DumpRoot) -> ScopedTokens {
        let mut out = ScopedTokens::default();
        out.add_layer(&dump.core);
        out.add_layer(&dump.mathlib);
        let read = |name: &str| std::fs::read_to_string(dump.root.join(name)).unwrap_or_default();
        for (_, names) in read_namespaces(&read("core.namespaces.jsonl")) {
            names.into_iter().for_each(|n| register(&mut out.core, n));
        }
        for (module, names) in read_namespaces(&read("mathlib.namespaces.jsonl")) {
            let Some(module) = module else { continue };
            for n in names {
                let mut n = n;
                while !n.is_anonymous() {
                    let mods = out.ns_modules.entry(n.clone()).or_default();
                    if !mods.contains(&module) {
                        mods.push(module.clone());
                    }
                    n = n.get_prefix();
                }
            }
        }
        out
    }

    /// With a file's own dump (its scoped records and namespaces) added.
    pub fn with_file(&self, local: Option<&RawLayer>, local_text: Option<&str>) -> ScopedTokens {
        let mut out = self.clone();
        if let Some(layer) = local {
            out.add_layer(layer);
        }
        out.own.clear();
        if let Some(text) = local_text {
            for (_, names) in read_namespaces(text) {
                names.into_iter().for_each(|n| register(&mut out.own, n));
            }
        }
        out
    }

    /// Registers a namespace the file enters (gold's `ns`).
    pub fn register(&mut self, ns: Name) {
        register(&mut self.own, ns);
    }

    /// `isNamespace` for a file with the module order `order`.
    pub fn is_namespace(&self, n: &Name, order: &ModuleOrder) -> bool {
        self.core.contains(n)
            || self.own.contains(n)
            || self.ns_modules.get(n).is_some_and(|mods| {
                mods.iter()
                    .any(|m| order.get(m).is_some_and(|i| i.has_data))
            })
    }

    /// `true` when the environment dump records `n` as a namespace that `module` registers.
    pub fn registered_by(&self, n: &Name, module: &Name) -> bool {
        self.ns_modules
            .get(n)
            .is_some_and(|mods| mods.iter().any(|m| m == module))
    }

    /// The scoped tokens of `namespaces`.
    pub fn tokens_of(&self, namespaces: &[Name]) -> BTreeSet<String> {
        namespaces
            .iter()
            .filter_map(|n| self.by_ns.get(n))
            .flat_map(|t| t.iter().cloned())
            .collect()
    }
}

/// Gold's `open` strings (Lean's `ToString OpenDecl`, **oldest first**: `ns`,
/// `ns hiding [a, b]`, `id → decl`, `[anonymous]` for the root namespace) as the open
/// declarations of a scope, **newest first** as Lean keeps them, for the library's
/// [`oxilean_syntax::env::resolve_namespace`] (W8 leftovers, L8: the one implementation).
pub fn gold_open_decls(open: &[String]) -> Vec<OpenDecl> {
    let name = |text: &str| {
        if text == "[anonymous]" {
            Name::anonymous()
        } else {
            Name::from_display(text).unwrap_or_else(|e| panic!("open string {text:?}: {e}"))
        }
    };
    open.iter()
        .rev()
        .map(|decl| {
            if let Some((id, target)) = decl.split_once(" → ") {
                OpenDecl::Explicit {
                    id: name(id),
                    decl_name: name(target),
                }
            } else if let Some((ns, hidden)) = decl.split_once(" hiding [") {
                OpenDecl::Simple {
                    ns: name(ns),
                    except: hidden.trim_end_matches(']').split(", ").map(name).collect(),
                }
            } else {
                OpenDecl::Simple {
                    ns: name(decl),
                    except: Vec::new(),
                }
            }
        })
        .collect()
}

fn ident_names(stx: &Syntax, out: &mut Vec<Name>) {
    match stx {
        Syntax::Ident(i) => out.push(i.val.clone()),
        Syntax::Node(n) => n.args.iter().for_each(|a| ident_names(a, out)),
        _ => {}
    }
}

/// **Parse time**: the namespaces whose scoped entries an inner open declaration activates for
/// the parser of its body (`withOpenDeclFnCore`, `Lean/Parser/Extension.lean`): every
/// identifier of `openSimple` and `openScoped`; `openOnly`, `openHiding` and `openRenaming`
/// activate nothing (real Lean, `tests/fixtures/r13_open_hiding.lean`: `open Foo hiding x
/// in #check ⊠` is `expected token`).
pub fn parse_time_opened_namespaces(stx: &Syntax, out: &mut Vec<Name>) {
    if let Syntax::Node(n) = stx {
        if super::choice::is_open_decl(stx) {
            out.extend(oxilean_syntax::parser::parse_time_open_ids(stx));
        } else {
            n.args
                .iter()
                .for_each(|a| parse_time_opened_namespaces(a, out));
        }
    }
}

/// **Elaboration time**: the namespaces whose scoped entries the open declarations of a tree
/// activate, as `elabOpenDecl` (`Lean/Elab/Open.lean`) does: every identifier of `openSimple`
/// and `openScoped`, the namespace of `openHiding`; `openOnly` (`open X (a b)`) and
/// `openRenaming` activate nothing.
pub fn opened_namespaces(stx: &Syntax, out: &mut Vec<Name>) {
    if let Syntax::Node(n) = stx {
        let kind = n.kind.to_string();
        let mut ids = Vec::new();
        match kind.as_str() {
            "Lean.Parser.Command.openScoped" | "Lean.Parser.Command.openSimple" => {
                ident_names(stx, &mut ids);
                out.extend(ids);
            }
            "Lean.Parser.Command.openHiding" => {
                ident_names(stx, &mut ids);
                out.extend(ids.into_iter().take(1));
            }
            "Lean.Parser.Command.openOnly" | "Lean.Parser.Command.openRenaming" => {}
            _ => n.args.iter().for_each(|a| opened_namespaces(a, out)),
        }
    }
}
