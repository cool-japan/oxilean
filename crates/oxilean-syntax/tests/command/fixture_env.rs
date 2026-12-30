//! **The environment of a fixture command** (shared by the run-by-default fixture gates of the
//! syntax commands, tasks 4.1 and 4.2): resolution against the toolchain grammar shipped with
//! the crate and the constants of the earlier commands, without the corpus. Its simplification
//! against Lean: parser names are resolved from the innermost namespace out and in the open
//! namespaces at the root (`resolveGlobalName` without aliases, protected names or
//! `hiding`/renaming).

#![allow(dead_code)]

use oxilean_syntax::command::env::{AliasInfo, CategoryInfo, CommandEnv};
use oxilean_syntax::command::names::mk_private_name;
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{OpenDecl, ParserResolution};
use oxilean_syntax::syntax::{Preresolved, Syntax};
use std::collections::HashMap;
use std::sync::Arc;

/// The planted fault of a run (feature `instrument-faults` only).
#[cfg(feature = "instrument-faults")]
pub type Fault = Option<oxilean_syntax::command::CommandFault>;
/// Without the feature there is no fault.
#[cfg(not(feature = "instrument-faults"))]
pub type Fault = Option<std::convert::Infallible>;

pub struct FixtureEnv<'a> {
    #[cfg_attr(not(feature = "instrument-faults"), allow(dead_code))]
    pub fault: Fault,
    pub main_module: Name,
    pub ns: Name,
    pub opens: Vec<Name>,
    pub categories: &'a HashMap<Name, CategoryInfo>,
    pub aliases: &'a HashMap<Name, AliasInfo>,
    pub is_parser: &'a dyn Fn(&Name) -> Option<bool>,
    pub contains: &'a dyn Fn(&Name) -> bool,
}

impl CommandEnv for FixtureEnv<'_> {
    fn main_module(&self) -> &Name {
        &self.main_module
    }

    fn curr_namespace(&self) -> &Name {
        &self.ns
    }

    fn open_decls(&self) -> Arc<[OpenDecl]> {
        self.opens
            .iter()
            .map(|ns| OpenDecl::Simple {
                ns: ns.clone(),
                except: Vec::new(),
            })
            .collect()
    }

    fn resolve_parser_name_in(
        &self,
        curr_namespace: &Name,
        open_decls: &[OpenDecl],
        ident: &Syntax,
    ) -> Vec<ParserResolution> {
        // `resolveParserNameCore`: a parser constant a quotation preresolved comes first.
        if let Syntax::Ident(node) = ident {
            for pre in &node.preresolved {
                if let Preresolved::Decl(n, fields) = pre {
                    if let (true, Some(is_descr)) = (fields.is_empty(), (self.is_parser)(n)) {
                        return vec![ParserResolution::Parser {
                            decl_name: n.clone(),
                            is_descr,
                        }];
                    }
                }
            }
        }
        let id = ident.get_id().erase_macro_scopes();
        if self.categories.contains_key(&id) {
            return vec![ParserResolution::Category(id)];
        }
        let found = |c: &Name| -> Vec<ParserResolution> {
            let mut out = Vec::new();
            for n in [c.clone(), mk_private_name(&self.main_module, c)] {
                if let Some(is_descr) = (self.is_parser)(&n) {
                    out.push(ParserResolution::Parser {
                        decl_name: n,
                        is_descr,
                    });
                }
            }
            out
        };
        let mut scope = curr_namespace.clone();
        while !scope.is_anonymous() {
            let r = found(&scope.append(&id));
            if !r.is_empty() {
                return r;
            }
            scope = scope.get_prefix();
        }
        let mut r = found(&id);
        for o in open_decls {
            if let OpenDecl::Simple { ns, .. } = o {
                r.extend(found(&ns.append(&id)));
            }
        }
        if !r.is_empty() {
            return r;
        }
        if self.aliases.contains_key(&id) {
            return vec![ParserResolution::Alias(id)];
        }
        Vec::new()
    }

    fn alias_info(&self, alias: &Name) -> Option<AliasInfo> {
        self.aliases.get(alias).cloned()
    }

    fn category(&self, cat: &Name) -> Option<CategoryInfo> {
        self.categories.get(cat).cloned()
    }

    fn contains(&self, name: &Name) -> bool {
        (self.contains)(name)
    }

    /// No command of these fixtures stands in a scope with a `variable` (the one fixture that
    /// has some, `parser_attr_cases`, puts an environment over this one that says so). Without
    /// this answer the handlers do not know, and an item read a second time is a gap.
    fn section_variables(&self) -> Option<bool> {
        Some(false)
    }

    #[cfg(feature = "instrument-faults")]
    fn fault(&self) -> Option<oxilean_syntax::command::CommandFault> {
        self.fault
    }
}

/// The categories of a grammar layer, as the handlers read them.
pub fn layer_categories(
    layer: &oxilean_syntax::grammar::GrammarLayer,
) -> HashMap<Name, CategoryInfo> {
    layer
        .categories()
        .map(|c| {
            (
                c.name.clone(),
                CategoryInfo {
                    decl_name: c.decl.clone(),
                    behavior: c.behavior,
                },
            )
        })
        .collect()
}

/// The parser aliases of a grammar layer, as the handlers read them.
pub fn layer_aliases(layer: &oxilean_syntax::grammar::GrammarLayer) -> HashMap<Name, AliasInfo> {
    layer
        .aliases()
        .map(|a| {
            (
                a.alias.clone(),
                AliasInfo {
                    decl_name: a.decl.clone(),
                    arity: a.arity,
                    stack_sz: a.stack_size.and_then(|s| usize::try_from(s).ok()),
                    auto_group_args: a.auto_group_args,
                    kind: a.kind.clone(),
                },
            )
        })
        .collect()
}
