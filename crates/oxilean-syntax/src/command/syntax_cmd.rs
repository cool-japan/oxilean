//! **`Lean.Elab.Command.elabSyntax`** (`Lean/Elab/Syntax.lean`, lines 427-484) and
//! **`elabSyntaxAbbrev`** (lines 489-499).

use super::descr::to_parser_descr;
use super::env::CommandEnv;
use super::names::{is_atom_like_syntax, mk_private_name, name_prefixes, syntax_generated_name};
use super::outcome::{
    elab_error, not_implemented, AttrKind, CommandEffect, ConstValue, DeclaredConst, HandlerResult,
    Outcome, ParserRegistration,
};
use super::prec::{expand_opt_named_prio, expand_opt_precedence};
use crate::env::context::Visibility;
use crate::grammar::DescrTree;
use crate::name::Name;
use crate::parser::{LEAD_PREC, MAX_PREC};
use crate::syntax::Syntax;
use std::sync::{Arc, OnceLock};

struct CmdKinds {
    syntax: Name,
    syntax_abbrev: Name,
    scoped: Name,
    local: Name,
    attr_instance: Name,
    attr_simple: Name,
    deprecated: Name,
    named_name: Name,
    private: Name,
    attr_kind: Name,
}

fn cmd_kinds() -> &'static CmdKinds {
    static CELL: OnceLock<CmdKinds> = OnceLock::new();
    CELL.get_or_init(|| CmdKinds {
        syntax: Name::dotted("Lean.Parser.Command.syntax"),
        syntax_abbrev: Name::dotted("Lean.Parser.Command.syntaxAbbrev"),
        scoped: Name::dotted("Lean.Parser.Term.scoped"),
        local: Name::dotted("Lean.Parser.Term.local"),
        attr_instance: Name::dotted("Lean.Parser.Term.attrInstance"),
        attr_simple: Name::dotted("Lean.Parser.Attr.simple"),
        deprecated: Name::dotted("Lean.deprecated"),
        named_name: Name::dotted("Lean.Parser.Command.namedName"),
        private: Name::dotted("Lean.Parser.Command.private"),
        attr_kind: Name::dotted("Lean.Parser.Term.attrKind"),
    })
}

/// The node kind of the `syntax` command.
pub fn syntax_kind() -> &'static Name {
    &cmd_kinds().syntax
}

/// The node kind of the syntax abbreviation command.
pub fn syntax_abbrev_kind() -> &'static Name {
    &cmd_kinds().syntax_abbrev
}

/// `Term.attrKind` (`Lean.Parser.Term.attrKind := optional (scoped <|> local)`): global,
/// scoped in the current namespace, or local.
pub fn attr_kind_of(stx: &Syntax, curr_namespace: &Name) -> AttrKind {
    let k = cmd_kinds();
    match stx.get_arg(0).get_args().first() {
        Some(x) if x.is_of_kind(&k.scoped) => AttrKind::Scoped(curr_namespace.clone()),
        Some(x) if x.is_of_kind(&k.local) => AttrKind::Local,
        _ => AttrKind::Global,
    }
}

/// Whether Lean elaborates the command `stx` with exporting on (`withExporting`, which only a
/// `module` file honours, `Environment.setExporting`): `elabSyntax` sets
/// `isExporting := !isLocalAttrKind attrKind` (`Lean/Elab/Syntax.lean`, line 432), and the
/// commands that expand into a `syntax` command with their `attrKind` (`macro`, `elab`,
/// `notation`, the mixfix commands, `binder_predicate`; `Lean/Elab/Macro.lean`, line 25,
/// `Notation.lean`, line 143, `Mixfix.lean`, line 36) and `macro_rules`
/// (`Lean/Elab/MacroRules.lean`, line 65) do the same: the rule is a `Term.attrKind` among the
/// command's arguments that is not `local`. `elabSyntaxAbbrev` (lines 489-492) exports for an
/// explicit `public` visibility; without one it exports when the scope is public
/// (`public section`): this function answers for a scope that is not
/// ([`elaborated_exporting_in`] takes the scope's `isPublic`).
///
/// ```
/// use oxilean_syntax::command::syntax_cmd::elaborated_exporting;
/// use oxilean_syntax::frontend::{FileConfig, Frontend};
/// let frontend = Frontend::toolchain().expect("shipped data");
/// let text = "syntax \"x1\" : term\nlocal syntax \"x2\" : term\npublic syntax x3 := num\n";
/// let out = frontend.parse_file(text, &FileConfig::plain("A.lean"));
/// let exporting: Vec<bool> =
///     out.commands[..3].iter().map(|c| elaborated_exporting(&c.output.syntax)).collect();
/// assert_eq!(exporting, [true, false, true]);
/// ```
pub fn elaborated_exporting(stx: &Syntax) -> bool {
    elaborated_exporting_in(stx, false)
}

/// [`elaborated_exporting`] in a scope that is public (`scope_is_public`: inside a
/// `public section`, [`crate::env::CommandScope::is_public`]) or not: a syntax abbreviation
/// without visibility exports exactly in a public scope (`elabSyntaxAbbrev`,
/// `Lean/Elab/Syntax.lean`, lines 489-492: `match vis? with | none => sc.isPublic | some v =>
/// v matches public`).
///
/// ```
/// use oxilean_syntax::command::syntax_cmd::elaborated_exporting_in;
/// use oxilean_syntax::frontend::{FileConfig, Frontend};
/// let frontend = Frontend::toolchain().expect("shipped data");
/// let out = frontend.parse_file("syntax x3 := num\n", &FileConfig::plain("A.lean"));
/// let stx = &out.commands[0].output.syntax;
/// assert!(!elaborated_exporting_in(stx, false));
/// assert!(elaborated_exporting_in(stx, true));
/// ```
pub fn elaborated_exporting_in(stx: &Syntax, scope_is_public: bool) -> bool {
    let k = cmd_kinds();
    if stx.is_of_kind(&k.syntax_abbrev) {
        return match visibility_of(stx.get_arg(1)) {
            Visibility::Regular => scope_is_public,
            v => v == Visibility::Public,
        };
    }
    stx.get_args()
        .iter()
        .find(|a| a.is_of_kind(&k.attr_kind))
        .is_some_and(|a| attr_kind_of(a, &Name::anonymous()) != AttrKind::Local)
}

/// The `attrInstance`s of `optional (Term.attributes)`: `@[` sepBy1 attrInstance ", " `]`.
fn attr_instances(stx: &Syntax) -> Vec<&Syntax> {
    let k = cmd_kinds();
    stx.get_args()
        .iter()
        .flat_map(|attrs| attrs.get_arg(1).get_args())
        .filter(|a| a.is_of_kind(&k.attr_instance))
        .collect()
}

/// The checks of the user attributes of a `syntax` command that bear on what it registers:
/// `getSyntaxDeprecation?` rejects `@[deprecated id]`; a user-given parser attribute (`<cat>_parser`,
/// Lean's naming of the attributes `registerParserCategory` creates) would register the
/// parser a second time, which this port does not model.
fn check_attributes(stx: &Syntax) -> HandlerResult<()> {
    let k = cmd_kinds();
    for inst in attr_instances(stx) {
        let attr = inst.get_arg(1);
        if attr.is_of_kind(&k.deprecated) && !attr.get_arg(1).is_none() {
            return elab_error("`[deprecated]` on syntax cannot specify a replacement declaration");
        }
        if attr.is_of_kind(&k.attr_simple) {
            let name = attr.get_arg(0).get_id();
            if name.last_str().is_some_and(|s| s.ends_with("_parser")) {
                return not_implemented(format!(
                    "user parser attribute `{name}` on a syntax command"
                ));
            }
        }
    }
    Ok(())
}

/// The visibility of an `optional visibility` node (`elabVisibility`,
/// `Lean/Elab/DeclModifiers.lean`, lines 91-118).
fn visibility_of(stx: &Syntax) -> Visibility {
    let k = cmd_kinds();
    match stx.get_args().first() {
        Some(v) if v.is_of_kind(&k.private) => Visibility::Private,
        Some(_) => Visibility::Public,
        None => Visibility::Regular,
    }
}

/// The declaration name of `def n` in the current namespace, private when `private` (`local`
/// attribute kind: `visibility.ofAttrKind`).
///
/// `mkDeclName` (`Lean/Elab/DeclUtil.lean`): a name written with the root component `_root_`
/// is the declaration's full name without it (and without the namespace); any other name is
/// appended to the current namespace. The node kind of `elabSyntax` is made differently (the
/// namespace and the name as written, `_root_` kept): checked against real Lean in
/// `tests/fixtures/command/generated_cases.lean` (cases `r01` to `r07`).
fn decl_name(env: &dyn CommandEnv, n: &Name, private: bool) -> Name {
    let root = Name::mk_simple("_root_");
    let full = if root.is_prefix_of(n) {
        n.replace_prefix(&root, &Name::anonymous())
    } else {
        env.curr_namespace().append(n)
    };
    if private {
        mk_private_name(env.main_module(), &full)
    } else {
        full
    }
}

fn namespaces_of(decl: &Name) -> Vec<Name> {
    let mut v = name_prefixes(decl);
    v.reverse();
    v
}

/// **`elabSyntax`**: `$[doc]? $[@[attrs]]? attrKind syntax $[:prec]? $[(name := n)]?
/// $[(priority := p)]? ps* : cat`.
///
/// `elabSyntax` elaborates `@[attrs, attrKind cat_parser prio] def declName : ParserDescr :=
/// …` (`Lean/Elab/Syntax.lean`, lines 340-380). The attribute's kind goes through
/// `toAttributeKind` (`Lean/Elab/Attributes.lean`, line 38): `scoped` outside any namespace
/// throws "Scoped attributes must be used inside namespaces". The definition elaborates and
/// stays declared, the attribute is logged and dropped (each attribute under its own
/// `logException`, as in [`super::pdef`]): the command declares the constant and registers
/// no parser (the W9 gatekeeper's fix GK-10; checked against real Lean by the mini corpus
/// `w9c_c09_scoped_reuse`, where a later `syntax "q1"` gets the kind `termQ1_1` and a later
/// `(name := q4k)` is "already declared").
pub fn elab_syntax(env: &dyn CommandEnv, stx: &Syntax) -> Outcome {
    syntax_registration(env, stx).map_or_else(
        |e| e.into_outcome(),
        |(reg, _)| {
            let decl = reg.decl.clone();
            let trailing = !reg.leading;
            let tree = reg.tree.clone();
            let scoped_outside_namespace =
                matches!(reg.attr_kind, AttrKind::Scoped(_)) && env.curr_namespace().is_anonymous();
            let constants = vec![DeclaredConst {
                name: decl.clone(),
                value: ConstValue::Descr { trailing, tree },
            }];
            if scoped_outside_namespace {
                return Outcome::NoParserEffect(CommandEffect {
                    namespaces: namespaces_of(&decl),
                    constants,
                    errors: vec![SCOPED_OUTSIDE_NAMESPACE.to_owned()],
                    ..CommandEffect::default()
                });
            }
            Outcome::Registered(CommandEffect {
                categories: Vec::new(),
                namespaces: namespaces_of(&decl),
                constants,
                parsers: vec![reg],
                aliases: Vec::new(),
                errors: Vec::new(),
            })
        },
    )
}

/// The message of `toAttributeKind` (`Lean/Elab/Attributes.lean`, line 38) for `scoped` outside
/// any namespace.
pub const SCOPED_OUTSIDE_NAMESPACE: &str = "Scoped attributes must be used inside namespaces";

/// The registration `elabSyntax` makes, with the parser constants the description refers to.
pub fn syntax_registration(
    env: &dyn CommandEnv,
    stx: &Syntax,
) -> HandlerResult<(ParserRegistration, Vec<Name>)> {
    let k = cmd_kinds();
    if !(stx.is_of_kind(&k.syntax) && stx.get_num_args() == 10) {
        return elab_error("unsupported syntax (not a `syntax` command)");
    }
    check_attributes(stx.get_arg(1))?;
    let attr_kind = attr_kind_of(stx.get_arg(2), env.curr_namespace());
    let cat_id = stx.get_arg(9).get_id().erase_macro_scopes();
    if env.category(&cat_id).is_none() {
        return elab_error(format!("unknown category `{cat_id}`"));
    }
    // Under `withExporting (isExporting := !isLocalAttrKind attrKind)` (line 432).
    super::env::check_category_public(env, &cat_id)?;
    // `mkNullNode ps`.
    let syntax_parser = Syntax::mk_null_node(stx.get_arg(7).get_args().to_vec());
    let prec_default = if is_atom_like_syntax(&syntax_parser) {
        MAX_PREC
    } else {
        LEAD_PREC
    };
    let prec = match expand_opt_precedence(stx.get_arg(4))? {
        Some(p) => p,
        None => prec_default,
    };
    let given = stx
        .get_arg(5)
        .get_args()
        .first()
        .filter(|n| n.is_of_kind(&k.named_name))
        .map(|n| n.get_arg(3).get_id().clone());
    let name = match &given {
        Some(n) => n.clone(),
        None => syntax_generated_name(env, &cat_id, &syntax_parser),
    };
    let prio = expand_opt_named_prio(stx.get_arg(6))?;
    let local = attr_kind == AttrKind::Local;
    let mut kind = env.curr_namespace().append(&name);
    #[cfg(feature = "instrument-faults")]
    if super::has_fault(env, super::CommandFault::KindWithoutNamespace) {
        kind = name.clone();
    }
    if local {
        kind = mk_private_name(env.main_module(), &kind);
    }
    let descr = to_parser_descr(env, &syntax_parser, &cat_id)?;
    let decl = decl_name(env, &name, local);
    if given.is_some() && env.contains(&decl) {
        return elab_error(format!("'{decl}' has already been declared"));
    }
    if given.is_some() {
        // Step S4t (finding A-F1): the name is taken as free; Lean refuses it when a generator
        // made it (`env::generated`).
        if let Some(d) = env.declarations() {
            d.note_absent(&decl, crate::env::generated::AbsentSite::DeclName);
        }
    }
    let (leading, tree) = match descr.lhs_prec {
        Some(lhs_prec) => (
            false,
            DescrTree::TrailingNode {
                kind: kind.clone(),
                prec,
                lhs_prec,
                p: Box::new(descr.tree),
            },
        ),
        None => (
            true,
            DescrTree::Node {
                kind: kind.clone(),
                prec,
                p: Box::new(descr.tree),
            },
        ),
    };
    Ok((
        ParserRegistration {
            cat: cat_id,
            decl,
            kind,
            leading,
            prec,
            lhs_prec: descr.lhs_prec,
            prio,
            attr_kind,
            tree: Arc::new(tree),
        },
        descr.refs,
    ))
}

/// The constant a syntax abbreviation declares, with the parser constants it refers to.
pub fn syntax_abbrev_const(
    env: &dyn CommandEnv,
    stx: &Syntax,
) -> HandlerResult<(DeclaredConst, Vec<Name>)> {
    let k = cmd_kinds();
    if !(stx.is_of_kind(&k.syntax_abbrev) && stx.get_num_args() == 6) {
        return elab_error("unsupported syntax (not a syntax abbreviation)");
    }
    // `elabSyntaxAbbrev` (`Lean/Elab/Syntax.lean`, lines 487-494): `meta def` with the written
    // visibility, elaborated by `elabDeclaration` (the scope's exporting).
    let private = !env.infers_public(visibility_of(stx.get_arg(1)));
    let id = stx.get_arg(3).get_id().clone();
    let ps = Syntax::mk_null_node(stx.get_arg(5).get_args().to_vec());
    let descr = to_parser_descr(env, &ps, &Name::anonymous())?;
    let stx_node_kind = env.curr_namespace().append(&id);
    let decl = decl_name(env, &id, private);
    if env.contains(&decl) {
        return elab_error(format!("'{decl}' has already been declared"));
    }
    // Step S4t (finding A-F1): the name is taken as free (`env::generated`).
    if let Some(d) = env.declarations() {
        d.note_absent(&decl, crate::env::generated::AbsentSite::DeclName);
    }
    let tree = DescrTree::NodeWithAntiquot {
        name: id.to_string(),
        kind: stx_node_kind,
        p: Box::new(descr.tree),
    };
    Ok((
        DeclaredConst {
            name: decl,
            value: ConstValue::Descr {
                trailing: false,
                tree: Arc::new(tree),
            },
        },
        descr.refs,
    ))
}

/// **`elabSyntaxAbbrev`**: `$[doc]? $[vis]? syntax id := ps*` declares `id : ParserDescr :=
/// ParserDescr.nodeWithAntiquot "id" (currNamespace ++ id) (toParserDescr ps)` and registers
/// nothing.
pub fn elab_syntax_abbrev(env: &dyn CommandEnv, stx: &Syntax) -> Outcome {
    match syntax_abbrev_const(env, stx) {
        Ok((c, _)) => Outcome::NoParserEffect(CommandEffect {
            namespaces: namespaces_of(&c.name),
            constants: vec![c],
            ..CommandEffect::default()
        }),
        Err(e) => e.into_outcome(),
    }
}
