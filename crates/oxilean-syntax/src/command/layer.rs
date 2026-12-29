//! **What the earlier commands of one command left in the environment** (task 4.4, C-o).
//!
//! Several commands of Lean elaborate more than one command: `name_poly_vars` and
//! `name_power_vars` run `elabCommand` once per variable, the macros `register_simp_attr`,
//! `register_grind_attr` and `register_label_attr` expand to several commands that are
//! elaborated one after the other. Each is elaborated in the environment the previous ones
//! left: the constants they declared (which `mkUnusedBaseName` and the `has already been
//! declared` check of `elabSyntax` see), the categories they added, the parsers they declared
//! (resolvable by name).
//!
//! [`LayerEnv`] is a [`CommandEnv`] over a base environment plus the effects applied to it;
//! [`elaborate_in_sequence`] elaborates a list of commands with it, applying each command's
//! effect before the next is elaborated, and merges the effects into the one the whole command
//! has. The scope (current namespace, open declarations, `… in`) is the base's.
//!
//! An exception of one sub-command: `elabCommand` runs `withLogging`, so the exception is
//! logged and the loop of the caller goes on with the next sub-command (the same reason
//! `elabChoice` never tries a second alternative, [`super::wrap`]); the effects of the
//! sub-commands that succeeded stay. A sub-command that is not implemented makes the whole
//! command not implemented (what follows depends on what it would have registered).
//!
//! Resolution of a parser name follows `resolveParserNameCore` (`Lean/Parser/Extension.lean`,
//! line 794): a parser constant the identifier was preresolved to (a layer constant first),
//! then a category (the layer's first), then the global names (`resolveGlobalName`: the base
//! environment's answer and, through [`crate::env::resolve_global_name`] over the layer's
//! constants, those of the earlier sub-commands), then an alias. Known difference: when the base
//! environment and the layer find a name at *different* namespace levels, Lean keeps only the
//! innermost level, this port keeps both (the names the layer can hold were declared a moment
//! ago by this very command; no command of the corpus resolves one).

use super::env::{AliasInfo, CategoryInfo, CommandEnv, InScope, ScopeStep};
use super::names::mk_private_name;
use super::outcome::{CommandEffect, ConstValue, HandlerResult, Outcome};
use crate::env::{resolve_global_name, Declarations};
use crate::name::Name;
use crate::parser::{OpenDecl, ParserResolution};
use crate::syntax::{Preresolved, Syntax};
use std::collections::HashMap;
use std::sync::Arc;

/// **A base environment with the effects of the earlier sub-commands applied.**
pub struct LayerEnv<'a> {
    base: &'a dyn CommandEnv,
    /// Constants declared by the layer: `Some(is_descr)` for a parser, `None` for any other.
    constants: HashMap<Name, Option<bool>>,
    categories: HashMap<Name, CategoryInfo>,
    /// FAULT (`instrument-faults`): the layer forgets what it is given.
    #[cfg(feature = "instrument-faults")]
    forgetful: bool,
}

impl<'a> LayerEnv<'a> {
    /// The base environment, with nothing applied.
    pub fn new(base: &'a dyn CommandEnv) -> LayerEnv<'a> {
        LayerEnv {
            base,
            constants: HashMap::new(),
            categories: HashMap::new(),
            #[cfg(feature = "instrument-faults")]
            forgetful: super::has_fault(base, super::CommandFault::SubCommandsWithoutLayer),
        }
    }

    /// Applies the effect of a sub-command: its constants (a description or a category value)
    /// and its categories are visible to the next sub-command.
    pub fn apply(&mut self, effect: &CommandEffect) {
        #[cfg(feature = "instrument-faults")]
        if self.forgetful {
            return;
        }
        for c in &effect.constants {
            let parser = match c.value {
                ConstValue::Descr { .. } => Some(true),
                ConstValue::Parser(_) => Some(false),
                ConstValue::Category
                | ConstValue::Scalar(_)
                | ConstValue::MappingType
                | ConstValue::Mapping(_) => None,
            };
            self.constants.insert(c.name.clone(), parser);
        }
        for cat in &effect.categories {
            self.categories.insert(
                cat.name.clone(),
                CategoryInfo {
                    decl_name: cat.decl_name.clone(),
                    behavior: cat.behavior,
                },
            );
        }
    }

    /// The parser constant of the layer named `name`.
    fn parser(&self, name: &Name) -> Option<ParserResolution> {
        match self.constants.get(name) {
            Some(Some(is_descr)) => Some(ParserResolution::Parser {
                decl_name: name.clone(),
                is_descr: *is_descr,
            }),
            _ => None,
        }
    }
}

/// The declarations of the layer, for [`resolve_global_name`].
struct LayerDecls<'l> {
    main_module: &'l Name,
    constants: &'l HashMap<Name, Option<bool>>,
}

impl Declarations for LayerDecls<'_> {
    fn contains(&self, name: &Name) -> bool {
        self.constants.contains_key(name)
    }
    fn contains_decl(&self, name: &Name) -> bool {
        self.constants.contains_key(name)
    }
    fn is_protected(&self, _name: &Name) -> bool {
        false
    }
    fn aliases(&self, _alias: &Name, _skip_protected: bool) -> Vec<Name> {
        Vec::new()
    }
    fn private_candidates(&self, name: &Name) -> Vec<Name> {
        vec![mk_private_name(self.main_module, name)]
    }
}

impl CommandEnv for LayerEnv<'_> {
    fn main_module(&self) -> &Name {
        self.base.main_module()
    }

    fn curr_namespace(&self) -> &Name {
        self.base.curr_namespace()
    }

    fn open_decls(&self) -> Arc<[OpenDecl]> {
        self.base.open_decls()
    }

    fn resolve_parser_name_in(
        &self,
        curr_namespace: &Name,
        open_decls: &[OpenDecl],
        ident: &Syntax,
    ) -> Vec<ParserResolution> {
        let Syntax::Ident(node) = ident else {
            return Vec::new();
        };
        // A parser constant of the layer the identifier was preresolved to.
        for pre in &node.preresolved {
            if let Preresolved::Decl(n, fields) = pre {
                if let (true, Some(found)) = (fields.is_empty(), self.parser(n)) {
                    return vec![found];
                }
            }
        }
        let erased = node.val.erase_macro_scopes();
        if self.categories.contains_key(&erased) {
            return vec![ParserResolution::Category(erased)];
        }
        let from_base = self
            .base
            .resolve_parser_name_in(curr_namespace, open_decls, ident);
        if self.constants.is_empty() {
            return from_base;
        }
        let decls = LayerDecls {
            main_module: self.base.main_module(),
            constants: &self.constants,
        };
        let layer: Vec<ParserResolution> =
            resolve_global_name(&decls, curr_namespace, open_decls, &node.val)
                .into_iter()
                .filter(|(_, fields)| fields.is_empty())
                .filter_map(|(name, _)| self.parser(&name))
                .collect();
        match from_base.first() {
            Some(ParserResolution::Category(_)) => from_base,
            Some(ParserResolution::Parser { .. }) => {
                let mut all = from_base;
                for r in layer {
                    if !all.contains(&r) {
                        all.push(r);
                    }
                }
                all
            }
            // No global name in the base: the layer's names come before an alias.
            _ if !layer.is_empty() => layer,
            _ => from_base,
        }
    }

    fn scope_after_steps(&self, steps: &[ScopeStep]) -> HandlerResult<InScope> {
        self.base.scope_after_steps(steps)
    }

    fn alias_info(&self, alias: &Name) -> Option<AliasInfo> {
        self.base.alias_info(alias)
    }

    fn category(&self, cat: &Name) -> Option<CategoryInfo> {
        self.categories
            .get(cat)
            .cloned()
            .or_else(|| self.base.category(cat))
    }

    fn contains(&self, name: &Name) -> bool {
        self.constants.contains_key(name) || self.base.contains(name)
    }

    fn contains_new_name(&self, name: &Name) -> bool {
        self.constants.contains_key(name) || self.base.contains_new_name(name)
    }

    /// The base's declarations (the layer's own constants are not among them: a command whose
    /// sub-commands declare constants is not a declaration).
    fn declarations(&self) -> Option<&dyn Declarations> {
        self.base.declarations()
    }

    fn const_info(&self, name: &Name) -> Option<super::pdef::ConstInfo> {
        self.base.const_info(name)
    }

    fn section_variables(&self) -> Option<bool> {
        self.base.section_variables()
    }

    fn section_variable_may_be(&self, name: &Name) -> bool {
        self.base.section_variable_may_be(name)
    }

    fn mutual_locals(&self) -> Option<Arc<[(Name, Name)]>> {
        self.base.mutual_locals()
    }

    fn without_reading(&self, ask: &mut dyn FnMut()) {
        self.base.without_reading(ask);
    }

    /// A category the layer declared is the file's own (its declaration is public, as
    /// `declare_syntax_cat` makes it); any other is the base's.
    fn category_needs_public_import(&self, cat: &Name) -> bool {
        !self.categories.contains_key(cat) && self.base.category_needs_public_import(cat)
    }

    fn infers_public(&self, visibility: crate::env::context::Visibility) -> bool {
        self.base.infers_public(visibility)
    }

    /// A parser constant of the layer is a `meta def` a syntax-defining command of the same
    /// command generated (`Lean/Elab/Syntax.lean`, lines 473-478, 493); any other is the base's.
    fn parser_runtime_only(&self, parser: &Name) -> bool {
        !self.constants.contains_key(parser) && self.base.parser_runtime_only(parser)
    }

    #[cfg(feature = "instrument-faults")]
    fn fault(&self) -> Option<super::CommandFault> {
        self.base.fault()
    }
}

/// **Elaborates commands one after the other**, each in the environment the previous ones left
/// (module documentation). `elab` is the handler of a sub-command; the result is the merged
/// effect (`Registered` when any sub-command registered a parser or a category, else
/// `NoParserEffect`), the first error when every sub-command failed, or the first
/// "not implemented".
pub fn elaborate_in_sequence<'c>(
    base: &dyn CommandEnv,
    commands: impl IntoIterator<Item = &'c Syntax>,
    elab: &dyn Fn(&dyn CommandEnv, &Syntax) -> Outcome,
) -> Outcome {
    let mut layer = LayerEnv::new(base);
    let mut merged = CommandEffect::default();
    let mut first_error: Option<Outcome> = None;
    let mut succeeded = 0usize;
    for cmd in commands {
        match elab(&layer, cmd) {
            Outcome::Registered(e) | Outcome::NoParserEffect(e) => {
                layer.apply(&e);
                merged.categories.extend(e.categories);
                merged.parsers.extend(e.parsers);
                merged.constants.extend(e.constants);
                merged.namespaces.extend(e.namespaces);
                succeeded += 1;
            }
            err @ Outcome::ElabError(_) => {
                if first_error.is_none() {
                    first_error = Some(err);
                }
            }
            ni @ Outcome::NotImplemented(_) => return ni,
        }
    }
    match first_error {
        Some(err) if succeeded == 0 => err,
        _ if merged.parsers.is_empty() && merged.categories.is_empty() => {
            Outcome::NoParserEffect(merged)
        }
        _ => Outcome::Registered(merged),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::outcome::DeclaredConst;
    use crate::grammar::DescrTree;
    use crate::parser::Options;
    use std::sync::Arc;

    /// A base environment that knows nothing but what it is told to resolve.
    struct Base {
        module: Name,
        ns: Name,
        resolved: Vec<ParserResolution>,
    }

    impl Base {
        fn new(resolved: Vec<ParserResolution>) -> Base {
            Base {
                module: Name::mk_simple("M"),
                ns: Name::mk_simple("N"),
                resolved,
            }
        }
    }

    impl CommandEnv for Base {
        fn main_module(&self) -> &Name {
            &self.module
        }
        fn curr_namespace(&self) -> &Name {
            &self.ns
        }
        fn open_decls(&self) -> Arc<[OpenDecl]> {
            Arc::from(Vec::new())
        }
        fn resolve_parser_name_in(
            &self,
            _: &Name,
            _: &[OpenDecl],
            _: &Syntax,
        ) -> Vec<ParserResolution> {
            self.resolved.clone()
        }
        fn scope_after_steps(&self, steps: &[ScopeStep]) -> HandlerResult<InScope> {
            Ok(InScope {
                curr_namespace: Name::mk_simple(&format!("S{}", steps.len())),
                open_decls: Arc::from(Vec::new()),
                options: Options::new(),
            })
        }
        fn alias_info(&self, _: &Name) -> Option<AliasInfo> {
            None
        }
        fn category(&self, _: &Name) -> Option<CategoryInfo> {
            None
        }
        fn contains(&self, _: &Name) -> bool {
            false
        }
    }

    fn effect_declaring(name: &str) -> CommandEffect {
        CommandEffect {
            constants: vec![DeclaredConst {
                name: Name::dotted(name),
                value: ConstValue::Descr {
                    trailing: false,
                    tree: Arc::new(DescrTree::Symbol { val: "x".into() }),
                },
            }],
            ..CommandEffect::default()
        }
    }

    fn parser(name: &str) -> ParserResolution {
        ParserResolution::Parser {
            decl_name: Name::dotted(name),
            is_descr: true,
        }
    }

    #[test]
    fn a_layer_sees_what_was_applied() {
        let base = Base::new(Vec::new());
        let mut layer = LayerEnv::new(&base);
        let n = Name::dotted("N.termX");
        assert!(!layer.contains(&n));
        layer.apply(&effect_declaring("N.termX"));
        assert!(layer.contains(&n));
        assert!(!base.contains(&n));
        let id = Syntax::mk_ident(Name::mk_simple("termX"));
        assert_eq!(layer.resolve_parser_name(&id), vec![parser("N.termX")]);
    }

    /// The order of `resolveParserNameCore`: preresolved, category, global names, alias.
    #[test]
    fn resolution_follows_resolve_parser_name_core() {
        let alias = ParserResolution::Alias(Name::mk_simple("termX"));
        let base = Base::new(vec![alias]);
        let mut layer = LayerEnv::new(&base);
        layer.apply(&effect_declaring("N.termX"));
        let id = Syntax::mk_ident(Name::mk_simple("termX"));
        // A global name of the layer comes before an alias of the base.
        assert_eq!(layer.resolve_parser_name(&id), vec![parser("N.termX")]);
        // Global names of the base and of the layer are both candidates.
        let base = Base::new(vec![parser("N.other")]);
        let mut layer = LayerEnv::new(&base);
        layer.apply(&effect_declaring("N.termX"));
        assert_eq!(
            layer.resolve_parser_name(&id),
            vec![parser("N.other"), parser("N.termX")]
        );
        // A preresolved layer constant comes before everything, a category included.
        let base = Base::new(vec![ParserResolution::Category(Name::mk_simple("termX"))]);
        let mut layer = LayerEnv::new(&base);
        layer.apply(&effect_declaring("N.termX"));
        let pre = Syntax::ident(
            crate::syntax::SourceInfo::None,
            "termX",
            Name::mk_simple("termX"),
            vec![Preresolved::Decl(Name::dotted("N.termX"), Vec::new())],
        );
        assert_eq!(layer.resolve_parser_name(&pre), vec![parser("N.termX")]);
        // A constant that is not a parser (a category value) is not resolved as one.
        let base = Base::new(Vec::new());
        let mut layer = LayerEnv::new(&base);
        layer.apply(&CommandEffect {
            constants: vec![DeclaredConst {
                name: Name::dotted("N.termX"),
                value: ConstValue::Category,
            }],
            ..CommandEffect::default()
        });
        assert!(layer.contains(&Name::dotted("N.termX")));
        assert!(layer.resolve_parser_name(&id).is_empty());
    }

    /// The layer forwards the scope of `… in` and `with_weak_namespace` to its base (the
    /// default of `scope_after_prefixes` goes through `scope_after_steps`).
    #[test]
    fn a_layer_forwards_the_scope_steps() {
        let base = Base::new(Vec::new());
        let layer = LayerEnv::new(&base);
        let prefix = Syntax::mk_atom("open");
        let scope = layer
            .scope_after_steps(&[
                ScopeStep::Weak(Name::mk_simple("A")),
                ScopeStep::Prefix(prefix.clone()),
            ])
            .expect("the base's scope");
        assert_eq!(scope.curr_namespace, Name::mk_simple("S2"));
        let scope = layer
            .scope_after_prefixes(&[prefix])
            .expect("the base's scope");
        assert_eq!(scope.curr_namespace, Name::mk_simple("S1"));
    }
}
