//! **Toolchain command macros the port expands** (step S4g, entry 2): the macros of the
//! toolchain that declare or register something, ported from their Lean definitions, so that
//! the driver elaborates their expansion like any command of the file (what it declares,
//! registers or opens is then followed by the code that follows those commands).
//!
//! Lean runs the entries of `macroAttribute` for a command's kind newest first
//! (`expandMacroImpl?`, `Lean/Elab/Util.lean`, lines 155-170): the file's own, then the
//! imports', then the toolchain's. The port asks this module only when neither the file nor an
//! import has an entry for the kind in force ([`super::driver`]'s expansion step), so the
//! toolchain's macro is the one Lean runs.
//!
//! **Why hand ports and not data.** The question of the step was whether the templates of these
//! macros could be read from the toolchain's source by the port's own reader (the reader of
//! `macro … => `(…)` templates, [`crate::command::cmd_macro`], and of macros written as code,
//! [`crate::command::macro_code`]). For `register_option` (`Lean/Data/Options.lean`, lines
//! 242-256) neither applies: its right-hand side is a `do` block (`TemplateError::NotAQuotation`
//! for the template reader), and the block calls `Syntax.find?`, matches on two `Option`s,
//! throws with `Macro.throwErrorAt` and calls the `private meta def declWithDeprecation`,
//! whose body matches a quotation pattern of category `attr` (lines 234-240): none of these is
//! in the closed set of `macro_code`. So the macro is ported here by hand from its definition:
//! the checks of the block are Rust, and the quotations it builds are Lean's own text (copied
//! from those lines) read by the port's template reader once ([`Templates`]), so that
//! `quoteSyntax`'s rules (macro scopes, the quotation context, `quote` of a name) are the
//! reader's, not a second copy.
//!
//! **Not ported: `seal` and `unseal`** (`Init/Notation.lean`, lines 1058-1062,
//! `` `(attribute [local irreducible] $fs:ident*) ``): their quotation has an identifier of its
//! own text (the attribute's name) inside `attribute`, which the template reader does not
//! instantiate ([`crate::command::cmd_macro::TemplateError::Preresolved`]: the namespace entries
//! `resolveNamespaceCore` would add are not computed); they stay `MacroNotExpanded`, with the
//! same missing part as an own macro whose template is `open Foo` (fixture `u_seal`).
//!
//! **Elaborators that elaborate a quotation.** `register_linter_set` (`Lean/Linter/Sets.lean`,
//! lines 32-38) is an `elab`, not a macro: it adds the set to `linterSetsExt` (`insertLinterSet`,
//! lines 18-20: an environment extension the parser never reads, nothing the driver's state
//! holds) and then elaborates the command its quotation builds with `elabCommand` (under
//! `withMacroExpansion`, which only records the expansion for the info trees). The quotation
//! runs in the elaborator's `CommandElabM`, whose macro scope is the one `elabCommand` took for
//! the command (`withFreshMacroScope`, `Lean/Elab/Command.lean`, line 780; no macro entry of the
//! kind exists, so `expandMacroImpl?` takes none): [`is_elaborator`] tells the driver to give
//! the expansion that scope instead of a fresh one. The elaborator's check-free body is ported
//! the same way: its quotation is Lean's text read by the template reader. `$[$doc?]?` (an
//! optional splice, which the template reader does not instantiate) is the optional node of
//! `declModifiers`' doc comment: with a doc comment the node holds it, without one it is empty,
//! so two templates, one per case, give Lean's two trees.
//!
//! **Preresolved names.** Lean's `quoteSyntax` (`Lean/Elab/Quotation.lean`, lines 114-130)
//! records with every identifier of a quotation the global constants `resolveGlobalName` finds
//! for it where the quotation is written; the identifier itself gets the macro scope of the
//! expansion, so it resolves only through that record (`resolveName`,
//! `Lean/Elab/Term/TermElabM.lean`, lines 2315-2325). The port's template reader records none
//! (its module documentation says why), so this module adds them to the identifiers of its
//! templates, resolved in the scope of the macro's definition (namespace `Lean.Option`, no
//! `open`, `Lean/Data/Options.lean`, line 190; namespace `Lean.Linter` with
//! `open Lean.Elab.Command`, `Lean/Linter/Sets.lean`, lines 16 and 32) against the toolchain's
//! declarations. The
//! namespace entries `resolveNamespaceCore` adds are not computed (they are read only where a
//! command resolves the identifier as a namespace: `open`, `export`, `namespace`, none of which
//! these templates contain).

use crate::command::cmd_macro::CommandMacro;
use crate::env::decls::{FileDecls, ImportedDecls, ModuleView};
use crate::name::Name;
use crate::parser::OpenDecl;
use crate::syntax::{Preresolved, Syntax, SyntaxIdent};
use std::sync::{Arc, OnceLock};

/// The kind of `register_option` (`Lean/Data/Options.lean`, line 242).
pub(crate) const REGISTER_OPTION: &str = "Lean.Option.registerOption";

/// The kind of `register_linter_set` (`Lean/Linter/Sets.lean`, line 34).
pub(crate) const REGISTER_LINTER_SET: &str = "Lean.Linter.«command_Register_linter_set_:=_»";

/// The quotation of `register_linter_set` (`Lean/Linter/Sets.lean`, line 36), as the
/// right-hand side of a `macro` whose arguments bind the antiquotations positionally: first with
/// the doc comment (`$[$doc?]?` with `some doc`), then without it (`none`).
const LINTER_SET_TEMPLATE_TEXT: &str = r#"macro doc:docComment "register_linter_set" name:ident " := " decl:ident* : command => `($doc:docComment meta initialize $name : Lean.Option Bool ← Lean.Linter.registerSet $(quote name.getId))
macro "register_linter_set" name:ident " := " decl:ident* : command => `(meta initialize $name : Lean.Option Bool ← Lean.Linter.registerSet $(quote name.getId))
"#;

/// `resolveGlobalName` in a fixed scope: the constants an identifier resolves to, each with its
/// field accesses.
type GlobalResolver<'a> = dyn Fn(&Name) -> Vec<(Name, Vec<String>)> + 'a;

/// The templates of `register_linter_set` and the scope they resolve names in.
struct LinterSetTemplates {
    with_doc: CommandMacro,
    without_doc: CommandMacro,
    scope: DefScope,
}

/// The scope of a quotation's definition: the declarations name resolution sees, the namespace
/// and the `open` declarations (`resolveGlobalName` at the quotation).
struct DefScope {
    decls: FileDecls,
    namespace: Name,
    opens: Vec<OpenDecl>,
}

impl DefScope {
    fn resolve(&self, id: &Name) -> Vec<(Name, Vec<String>)> {
        crate::env::resolve_global_name(&self.decls, &self.namespace, &self.opens, id)
    }
}

/// The quotations of `register_option` and `declWithDeprecation`, as Lean wrote them
/// (`Lean/Data/Options.lean`, lines 234-240 and 256), each as the right-hand side of a `macro`
/// whose arguments bind the antiquotations positionally. The first is the macro's own pattern.
/// The second is line 256 with `$decl` replaced by the quotation of line 238 that
/// `declWithDeprecation` gives it (an antiquotation inserts its syntax as it is, and both
/// quotations run in the one `MacroM` call of the expansion, with its one macro scope, so the
/// tree is the same); `since`, `text` and `newName` are bound to the terms of lines 235-237.
const TEMPLATE_TEXT: &str = r#"macro mods:declModifiers "register_option" name:ident " : " type:term " := " decl:term : command => `($mods:declModifiers initialize $name : Lean.Option $type ← Lean.Option.register $(quote name.getId) $decl)
macro mods:declModifiers "register_option" name:ident " : " type:term " := " decl:term since:term text:term newName:term : command => `($mods:declModifiers initialize $name : Lean.Option $type ← Lean.Option.register $(quote name.getId) { ($decl : Lean.Option.Decl $type) with deprecation? := some { since := $since, text? := $text, newName? := $newName } })
macro "a" text:str "z" : term => `(some $text)
macro "b" : term => `(none)
macro "c" id:ident "z" : term => `(some ($id).name)
macro "d" : term => `("")
"#;

/// The templates of [`TEMPLATE_TEXT`], in its order.
struct Templates {
    plain: CommandMacro,
    deprecated: CommandMacro,
    some_text: CommandMacro,
    none: CommandMacro,
    some_name: CommandMacro,
    empty_str: CommandMacro,
    /// The toolchain's declarations, for the preresolved names.
    decls: FileDecls,
}

/// The declarations name resolution sees in the toolchain module `module` when the quotations
/// are elaborated: the toolchain's (a superset; the tests `register_option_preresolution` and
/// `register_linter_set_preresolution` check that the names of the templates resolve to the
/// constants of the module and its imports, with no other candidate in the whole toolchain).
fn toolchain_decls(module: &str) -> Result<FileDecls, String> {
    let toolchain = super::toolchain::Toolchain::shipped().map_err(|e| e.to_string())?;
    let index = toolchain.decls().map_err(|e| e.to_string())?;
    Ok(FileDecls {
        imported: ImportedDecls::new(index, &|_| ModuleView::All),
        main_module: Name::dotted(module),
        is_module: true,
        ..FileDecls::default()
    })
}

/// The declarations of `Lean.Data.Options` ([`toolchain_decls`]).
fn options_decls() -> Result<FileDecls, String> {
    toolchain_decls("Lean.Data.Options")
}

/// The `macro` commands of `text` read as templates, each with names resolved by `resolve`
/// (`file` names the toolchain file the text is copied from).
fn read_templates(
    text: &str,
    file: &str,
    resolve: &GlobalResolver<'_>,
) -> Result<Vec<CommandMacro>, String> {
    let frontend = super::Frontend::toolchain().map_err(|e| e.to_string())?;
    let out = frontend.parse_file(text, &super::FileConfig::plain(file));
    let resolve = |id: &Name| -> Option<Vec<(Name, Vec<String>)>> { Some(resolve(id)) };
    out.commands
        .iter()
        .filter(|c| {
            !c.output
                .syntax
                .is_of_kind(&Name::dotted("Lean.Parser.Command.eoi"))
        })
        .map(|c| {
            let m = CommandMacro::of_macro_in(&c.output.syntax, &resolve)
                .ok_or_else(|| format!("a template of {file} does not read"))?;
            m.instantiable()
                .map_err(|e| format!("a template of {file}: {e}"))?;
            Ok(m)
        })
        .collect()
}

fn linter_set_templates() -> Result<&'static LinterSetTemplates, String> {
    static CELL: OnceLock<Result<LinterSetTemplates, String>> = OnceLock::new();
    CELL.get_or_init(|| {
        let scope = DefScope {
            decls: toolchain_decls("Lean.Linter.Sets")?,
            namespace: Name::dotted("Lean.Linter"),
            opens: vec![OpenDecl::Simple {
                ns: Name::dotted("Lean.Elab.Command"),
                except: Vec::new(),
            }],
        };
        let mut macros =
            read_templates(LINTER_SET_TEMPLATE_TEXT, "Lean/Linter/Sets.lean", &|id| {
                scope.resolve(id)
            })?
            .into_iter();
        let mut next = || {
            macros
                .next()
                .ok_or_else(|| "a template of register_linter_set is missing".to_string())
        };
        Ok(LinterSetTemplates {
            with_doc: next()?,
            without_doc: next()?,
            scope,
        })
    })
    .as_ref()
    .map_err(Clone::clone)
}

/// `resolveGlobalName` in `namespace Lean.Option` without `open` (`Lean/Data/Options.lean`).
fn resolve_in_options(decls: &FileDecls, id: &Name) -> Vec<(Name, Vec<String>)> {
    crate::env::resolve_global_name(decls, &Name::dotted("Lean.Option"), &[], id)
}

fn templates() -> Result<&'static Templates, String> {
    static CELL: OnceLock<Result<Templates, String>> = OnceLock::new();
    CELL.get_or_init(|| {
        let decls = options_decls()?;
        let frontend = super::Frontend::toolchain().map_err(|e| e.to_string())?;
        let out = frontend.parse_file(
            TEMPLATE_TEXT,
            &super::FileConfig::plain("Lean/Data/Options.lean"),
        );
        let resolve = |id: &Name| -> Option<Vec<(Name, Vec<String>)>> {
            Some(resolve_in_options(&decls, id))
        };
        let mut macros = out.commands.iter().map(|c| {
            CommandMacro::of_macro_in(&c.output.syntax, &resolve)
                .ok_or_else(|| "a template of register_option does not read".to_string())
                .and_then(|m| {
                    m.instantiable()
                        .map_err(|e| format!("a template of register_option: {e}"))?;
                    Ok(m)
                })
        });
        let mut next = || {
            macros
                .next()
                .unwrap_or_else(|| Err("a template of register_option is missing".into()))
        };
        Ok(Templates {
            plain: next()?,
            deprecated: next()?,
            some_text: next()?,
            none: next()?,
            some_name: next()?,
            empty_str: next()?,
            decls,
        })
    })
    .as_ref()
    .map_err(Clone::clone)
}

/// Whether the port expands commands of `kind` ([`expand`]).
pub(crate) fn is_ported(kind: &Name) -> bool {
    *kind == Name::dotted(REGISTER_OPTION) || is_elaborator(kind)
}

/// Whether the ported kind's code is an elaborator that elaborates its quotation with
/// `elabCommand` (the quotation takes the command's macro scope, not a fresh one).
pub(crate) fn is_elaborator(kind: &Name) -> bool {
    Name::from_display(REGISTER_LINTER_SET).is_ok_and(|k| k == *kind)
}

/// `Syntax.find?` (`Lean/Syntax.lean`): the first node, in pre-order, for which `p` holds.
fn find<'s>(stx: &'s Syntax, p: &dyn Fn(&Syntax) -> bool) -> Option<&'s Syntax> {
    if p(stx) {
        return Some(stx);
    }
    stx.get_args().iter().find_map(|a| find(a, p))
}

/// The expansion of a command of a ported kind, with `scope` the macro scope of the expansion
/// (`withFreshMacroScope` of `expandMacroImpl?`) and `quot_ctx` the quotation context (the
/// module being elaborated). `Err`: not expanded, with why: the macro's error
/// (`Macro.throwErrorAt`: Lean logs the message and the command does nothing else; the port
/// does not report it as Lean's message, the driver names the gap), a command of another shape,
/// or a template that did not read.
pub(crate) fn expand(stx: &Syntax, quot_ctx: &Name, scope: u64) -> Result<Syntax, String> {
    if is_elaborator(&stx.get_kind()) {
        let t = linter_set_templates()?;
        return match register_linter_set(t, stx, quot_ctx, scope) {
            Some(e) => Ok(preresolve(&|id| t.scope.resolve(id), &e, quot_ctx, scope)),
            None => Err("register_linter_set of another shape".into()),
        };
    }
    if !stx.is_of_kind(&Name::dotted(REGISTER_OPTION)) {
        return Err(format!("no port for {}", stx.get_kind()));
    }
    let t = templates()?;
    match register_option(t, stx, quot_ctx, scope)? {
        Some(e) => Ok(preresolve(
            &|id| resolve_in_options(&t.decls, id),
            &e,
            quot_ctx,
            scope,
        )),
        None => Err("register_option of another shape".into()),
    }
}

/// `register_linter_set` (`Lean/Linter/Sets.lean`, lines 34-38):
/// `doc?:(docComment)? "register_linter_set" name:ident " := " decl:ident*`. The pattern
/// matches the node of that syntax (five arguments: the optional doc comment, the atom, the
/// identifier, the atom, the identifiers); `insertLinterSet` changes nothing the driver's state
/// holds, so the expansion (the quotation of line 36) is all that follows. `None`: another
/// shape.
fn register_linter_set(
    t: &LinterSetTemplates,
    stx: &Syntax,
    quot_ctx: &Name,
    scope: u64,
) -> Option<Syntax> {
    if stx.get_num_args() != 5 || !stx.get_arg(2).is_ident() {
        return None;
    }
    let rest = &stx.get_args()[1..];
    match stx.get_arg(0).get_args() {
        [] => t
            .without_doc
            .expand(
                &Syntax::mk_node(stx.get_kind(), rest.to_vec()),
                quot_ctx,
                scope,
            )
            .ok(),
        [doc] => {
            let mut args = vec![doc.clone()];
            args.extend(rest.iter().cloned());
            t.with_doc
                .expand(&Syntax::mk_node(stx.get_kind(), args), quot_ctx, scope)
                .ok()
        }
        _ => None,
    }
}

/// `register_option` (`Lean/Data/Options.lean`, lines 242-256):
/// `mods:declModifiers "register_option" name:ident " : " type:term " := " decl:term`.
/// `Ok(None)`: not of the pattern's shape; `Err`: the macro's error.
fn register_option(
    t: &Templates,
    stx: &Syntax,
    quot_ctx: &Name,
    scope: u64,
) -> Result<Option<Syntax>, String> {
    if stx.get_num_args() != 7 {
        return Ok(None);
    }
    let mods = stx.get_arg(0);
    let decl = stx.get_arg(6);
    // `let attr? := mods.raw.find? (·.isOfKind ``Lean.deprecated)`.
    let deprecated = Name::dotted("Lean.deprecated");
    let attr = find(mods, &|s| s.is_of_kind(&deprecated));
    // `let field? := decl.raw.find? (·.getId == `deprecation?)`.
    let field_name = Name::mk_simple("deprecation?");
    let field = find(decl, &|s| s.get_id() == &field_name);
    match (attr, field) {
        (Some(_), Some(_)) => Err(
            "remove the `deprecation?` field: it is populated automatically from the option's \
             `@[deprecated]` attribute"
                .into(),
        ),
        (None, Some(_)) => Err(
            "do not set the `deprecation?` field directly; it is an internal implementation \
             detail. Deprecate the option with a `@[deprecated \"...\" (since := \"...\")]` \
             attribute instead"
                .into(),
        ),
        (Some(attr), None) => with_deprecation(t, stx, attr, quot_ctx, scope),
        (None, None) => Ok(t.plain.expand(stx, quot_ctx, scope).ok()),
    }
}

/// `declWithDeprecation attr type decl` (`Lean/Data/Options.lean`, lines 234-240) and the
/// quotation of line 256 around it. The pattern
/// `deprecated $[$id?]? $[$text?]? $[$_typeChanged?]? $[(since := $since?)]?` is the node of the
/// attribute's parser (`Init/Notation.lean`, lines 646-647: five arguments, the last a group
/// `" (" &"since" " := " str ")"`); another shape returns `decl` unchanged.
fn with_deprecation(
    t: &Templates,
    stx: &Syntax,
    attr: &Syntax,
    quot_ctx: &Name,
    scope: u64,
) -> Result<Option<Syntax>, String> {
    if attr.get_num_args() != 5 {
        return Ok(t.plain.expand(stx, quot_ctx, scope).ok());
    }
    let opt = |i: usize| attr.get_arg(i).get_args().first().cloned();
    let id = opt(1);
    let text = opt(2);
    let since = attr
        .get_arg(4)
        .get_args()
        .first()
        .map(|_| attr.get_arg(4).get_arg(3).clone());
    // The use nodes of the small templates: the command in the slots of their atoms, so that
    // the synthetic positions are the command's (`SourceInfo.fromRef` of the macro's ref).
    let sub = |m: &CommandMacro, args: Vec<Syntax>| {
        m.expand(&Syntax::mk_null_node(args), quot_ctx, scope).ok()
    };
    // `let since : Term ← match since? with | some s => pure s | none => `("")`.
    let since = match since {
        Some(s) => Some(s),
        None => sub(&t.empty_str, vec![stx.clone()]),
    };
    // `let text : Term ← match text? with | some text => `(some $text) | none => `(none)`.
    let text = match text {
        Some(x) => sub(&t.some_text, vec![stx.clone(), x, stx.clone()]),
        None => sub(&t.none, vec![stx.clone()]),
    };
    // `let newName : Term ← match id? with | some id => `(some ($id).name) | none => `(none)`.
    let new_name = match id {
        Some(x) => sub(&t.some_name, vec![stx.clone(), x, stx.clone()]),
        None => sub(&t.none, vec![stx.clone()]),
    };
    let (Some(since), Some(text), Some(new_name)) = (since, text, new_name) else {
        return Ok(None);
    };
    let mut args = stx.get_args().to_vec();
    args.extend([since, text, new_name]);
    let use_ = Syntax::mk_node(stx.get_kind(), args);
    Ok(t.deprecated.expand(&use_, quot_ctx, scope).ok())
}

/// The identifiers the templates wrote (those with the expansion's macro scope in the quotation
/// context) with the constants `resolveGlobalName` gives in the macro's scope as their
/// `preresolved` decls (`quoteSyntax`, `Lean/Elab/Quotation.lean`, lines 119-127).
fn preresolve(resolve: &GlobalResolver<'_>, stx: &Syntax, quot_ctx: &Name, scope: u64) -> Syntax {
    match stx {
        Syntax::Ident(id) => {
            // The identifiers `quoteSyntax` made: `addMacroScope quotCtx val scp` of their text.
            let view = id.val.extract_macro_scopes();
            if crate::name::add_macro_scope(quot_ctx, &view.name, scope) != id.val {
                return stx.clone();
            }
            let pre: Vec<Preresolved> = resolve(&view.name)
                .into_iter()
                .map(|(n, projs)| Preresolved::Decl(n, projs))
                .chain(id.preresolved.iter().cloned())
                .collect();
            Syntax::Ident(Arc::new(SyntaxIdent {
                info: id.info,
                raw_val: id.raw_val.clone(),
                val: id.val.clone(),
                preresolved: pre,
            }))
        }
        Syntax::Node(node) => {
            let args = node
                .args
                .iter()
                .map(|a| preresolve(resolve, a, quot_ctx, scope))
                .collect();
            Syntax::Node(Arc::new(crate::syntax::SyntaxNode {
                info: node.info,
                kind: node.kind.clone(),
                args,
            }))
        }
        _ => stx.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_option_templates_read() {
        let t = templates().expect("the templates read");
        assert!(t.plain.instantiable().is_ok());
    }

    /// The expansions of the three branches (Lean's text of the errors, the deprecated
    /// rewrite) and the preresolved head of the initializer.
    #[test]
    fn register_option_expansions() {
        let frontend = crate::frontend::Frontend::toolchain().expect("shipped data");
        let text = "import Lean\n\
            register_option foo.bar : Bool := { defValue := false, descr := \"x\" }\n\
            @[deprecated foo.bar (since := \"2026-01-01\")]\n\
            register_option foo.baz : Bool := { defValue := true }\n\
            register_option foo.qux : Bool := { defValue := true, deprecation? := none }\n";
        let out = frontend.parse_file(text, &crate::frontend::FileConfig::plain("M.lean"));
        let main = Name::mk_simple("M");
        let plain = expand(&out.commands[0].output.syntax, &main, 3).expect("expands");
        assert_eq!(
            plain.get_kind(),
            Name::dotted("Lean.Parser.Command.initialize")
        );
        let printed = format!("{plain:?}");
        assert!(printed.contains("Lean.Option.register"), "{printed}");
        let dep = expand(&out.commands[1].output.syntax, &main, 3).expect("expands");
        assert!(format!("{dep:?}").contains("deprecation?"));
        let err = expand(&out.commands[2].output.syntax, &main, 3).expect_err("an error");
        assert!(
            err.starts_with("do not set the `deprecation?` field directly"),
            "{err}"
        );
        // The head of the call carries Lean's preresolved constant.
        let mut heads = Vec::new();
        fn walk(s: &Syntax, out: &mut Vec<Vec<Preresolved>>) {
            if let Syntax::Ident(id) = s {
                if id.val.erase_macro_scopes() == Name::dotted("Lean.Option.register") {
                    out.push(id.preresolved.clone());
                }
            }
            for a in s.get_args() {
                walk(a, out);
            }
        }
        walk(&plain, &mut heads);
        assert_eq!(
            heads,
            vec![vec![Preresolved::Decl(
                Name::dotted("Lean.Option.register"),
                Vec::new()
            )]]
        );
    }

    /// The expansion's initializer is of the closed set of `frontend::initializers`.
    #[test]
    fn register_option_initializer_is_closed() {
        let t = templates().expect("the templates read");
        let frontend = crate::frontend::Frontend::toolchain().expect("shipped data");
        let text = "import Lean\nregister_option foo.bar : Bool := {\n  defValue := false\n  descr := \"x\"\n}\n";
        let out = frontend.parse_file(text, &crate::frontend::FileConfig::plain("M.lean"));
        // A quotation context as the driver gives it (`<main module>.<idx>._hygCtx`).
        let ctx = Name::mk_str(&Name::mk_num(&Name::mk_simple("M"), 7), "_hygCtx");
        let e = expand(&out.commands[0].output.syntax, &ctx, 3).expect("expands");
        let toolchain = crate::frontend::toolchain::Toolchain::shipped().expect("toolchain");
        let decls = toolchain.decls().expect("decls");
        let resolve = |id: &Name| -> Option<Name> {
            match crate::env::resolve_global_name(&t.decls, &Name::anonymous(), &[], id).as_slice()
            {
                [(c, f)] if f.is_empty() => Some(c.clone()),
                _ => None,
            }
        };
        let is_toolchain = |c: &Name| decls.contains_const(c);
        let why = crate::frontend::initializers::opaque_initializer_in(
            &e,
            &crate::frontend::initializers::Resolution {
                resolve: &resolve,
                is_toolchain: &is_toolchain,
                pure_lets: true,
                check_stored: true,
                reg_rows: true,
            },
        );
        assert_eq!(why, None, "{e:?}");
    }

    /// `register_linter_set` with and without a doc comment: the `initialize` of Lean's
    /// quotation (the doc comment in the modifiers' optional node), its head preresolved to
    /// `Lean.Linter.registerSet`, its initializer of the closed set, and the scope the command's.
    #[test]
    fn register_linter_set_expansions() {
        let frontend = crate::frontend::Frontend::toolchain().expect("shipped data");
        let text = "import Lean
            register_linter_set foo.set := linter.a linter.b
            /-- doc -/
register_linter_set foo.set2 :=
";
        let out = frontend.parse_file(text, &crate::frontend::FileConfig::plain("M.lean"));
        let ctx = Name::mk_str(&Name::mk_num(&Name::mk_simple("M"), 7), "_hygCtx");
        let kind = Name::from_display(REGISTER_LINTER_SET).expect("a kind");
        for (i, doc) in [(0, false), (1, true)] {
            let stx = &out.commands[i].output.syntax;
            assert_eq!(stx.get_kind(), kind);
            assert!(is_ported(&kind) && is_elaborator(&kind));
            let e = expand(stx, &ctx, 2).expect("expands");
            assert_eq!(e.get_kind(), Name::dotted("Lean.Parser.Command.initialize"));
            // `declModifiers`' doc comment slot.
            assert_eq!(
                e.get_arg(0).get_arg(0).get_num_args(),
                usize::from(doc),
                "{e:?}"
            );
            let printed = format!("{e:?}");
            assert!(printed.contains("registerSet"), "{printed}");
            let mut heads = Vec::new();
            fn walk(s: &Syntax, out: &mut Vec<(Name, Vec<Preresolved>)>) {
                if let Syntax::Ident(id) = s {
                    out.push((id.val.clone(), id.preresolved.clone()));
                }
                for a in s.get_args() {
                    walk(a, out);
                }
            }
            walk(&e, &mut heads);
            let head = heads
                .iter()
                .find(|(n, _)| n.erase_macro_scopes() == Name::dotted("Lean.Linter.registerSet"))
                .expect("the head");
            assert_eq!(
                head.0,
                crate::name::add_macro_scope(&ctx, &Name::dotted("Lean.Linter.registerSet"), 2)
            );
            assert_eq!(
                head.1,
                vec![Preresolved::Decl(
                    Name::dotted("Lean.Linter.registerSet"),
                    Vec::new()
                )]
            );
            let t = linter_set_templates().expect("templates");
            let toolchain = crate::frontend::toolchain::Toolchain::shipped().expect("toolchain");
            let decls = toolchain.decls().expect("decls");
            let resolve = |id: &Name| -> Option<Name> {
                match t.scope.resolve(id).as_slice() {
                    [(c, f)] if f.is_empty() => Some(c.clone()),
                    _ => None,
                }
            };
            let is_toolchain = |c: &Name| decls.contains_const(c);
            let why = crate::frontend::initializers::opaque_initializer_in(
                &e,
                &crate::frontend::initializers::Resolution {
                    resolve: &resolve,
                    is_toolchain: &is_toolchain,
                    pure_lets: true,
                    check_stored: true,
                    reg_rows: true,
                },
            );
            assert_eq!(why, None, "{e:?}");
        }
    }

    #[test]
    fn register_linter_set_preresolution() {
        let t = linter_set_templates().expect("the templates read");
        for (id, want) in [
            ("Lean.Linter.registerSet", "Lean.Linter.registerSet"),
            ("Lean.Option", "Lean.Option"),
            ("Bool", "Bool"),
        ] {
            let got = t.scope.resolve(&Name::dotted(id));
            assert_eq!(got, vec![(Name::dotted(want), Vec::new())], "{id}");
        }
    }

    #[test]
    fn register_option_preresolution() {
        let t = templates().expect("the templates read");
        for (id, want) in [
            ("Lean.Option.register", "Lean.Option.register"),
            ("Lean.Option.Decl", "Lean.Option.Decl"),
            ("Lean.Option", "Lean.Option"),
            ("some", "Option.some"),
            ("none", "Option.none"),
        ] {
            let got = resolve_in_options(&t.decls, &Name::dotted(id));
            assert_eq!(got, vec![(Name::dotted(want), Vec::new())], "{id}");
        }
    }
}
