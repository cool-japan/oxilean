//! **`Lean.Elab.Command.elabSyntax`** (`Lean/Elab/Syntax.lean`, lines 427-484) and
//! **`elabSyntaxAbbrev`** (lines 489-499).

use super::descr::{to_parser_descr, ParserDescrResult};
use super::env::CommandEnv;
use super::names::{
    is_atom_like_syntax, is_private_name, mk_private_name, name_prefixes, private_to_user_name,
    syntax_generated_name,
};
use super::outcome::{
    elab_error, not_implemented, AttrKind, CommandEffect, ConstValue, DeclaredConst, HandlerResult,
    Outcome, ParserRegistration,
};
use super::prec::{expand_opt_named_prio, expand_opt_precedence};
use crate::env::context::{may_name_local, written_definition_local, Visibility};
use crate::env::generated::AbsentSite;
use crate::env::Declarations;
use crate::grammar::DescrTree;
use crate::name::Name;
use crate::parser::{Prec, Prio, LEAD_PREC, MAX_PREC};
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
            // `attrInstance[1][0].getId.eraseMacroScopes` (`elabAttr`,
            // `Lean/Elab/Attributes.lean`, line 60): the name a template writes has scopes.
            let name = attr.get_arg(0).get_id().erase_macro_scopes();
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

/// The namespace a `scoped` attribute of the definition `def n` names in the namespace `ns`:
/// `expandNamespacedDeclaration` (`Lean/Elab/Declaration.lean`, lines 86-100, 150-158) opens the
/// namespace of a dotted name around the definition before its attributes are elaborated, so
/// `scoped syntax (name := X.c) ..` in `N` puts its parser in `N.X`, and outside every namespace
/// in `X`. A name below `_root_`, an atomic one (each without its macro scopes) and one that
/// ends in a number open none. The RULE of a `scoped notation` is written in a `macro_rules` of
/// its own and stays in `ns` ([`crate::frontend::rules::rule_attr_kind`]). Real Lean:
/// `p11_scope_forms`, `p11_scope_root` (step S4w, part B, entry S4w-74).
fn scope_of_declaration(ns: &Name, n: &Name) -> Name {
    match crate::env::context::declared_namespace(n) {
        Some((pre, _)) => ns.append(&pre),
        None => ns.clone(),
    }
}

/// The error of `ensureValidNamespace` for the definition `def n` a command generates
/// ([`crate::env::context::refused_root_name`]): the definition does not enter.
fn check_root_name(n: &Name) -> HandlerResult<()> {
    match crate::env::context::refused_root_name(n) {
        Some(issue) => elab_error(issue.to_string()),
        None => Ok(()),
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
/// throws "Scoped attributes must be used inside namespaces" (a dotted name of the definition
/// opens one: `scope_of_declaration`). The definition elaborates and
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
            let scoped_outside_namespace = is_scoped_outside_namespace(&reg.attr_kind);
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

/// Whether `toAttributeKind` (`Lean/Elab/Attributes.lean`, line 38) refuses the attribute kind:
/// `scoped`, and no namespace is open.
fn is_scoped_outside_namespace(kind: &AttrKind) -> bool {
    matches!(kind, AttrKind::Scoped(ns) if ns.is_anonymous())
}

/// The message of `toAttributeKind` (`Lean/Elab/Attributes.lean`, line 38) for `scoped` outside
/// any namespace.
pub const SCOPED_OUTSIDE_NAMESPACE: &str = "Scoped attributes must be used inside namespaces";

/// What `elabSyntax` has made of its command when it elaborates the definition it writes.
struct SyntaxRead {
    cat: Name,
    /// The name of the definition as the command has it.
    name: Name,
    /// The name is written (`(name := n)`), not made from the items.
    given: bool,
    prec: Prec,
    prio: Prio,
    attr_kind: AttrKind,
    kind: Name,
    /// The constant.
    decl: Name,
    descr: ParserDescrResult,
}

impl SyntaxRead {
    /// The errors of the definition itself, which the nested `elabCommand` (`Lean/Elab/Syntax.lean`,
    /// line 481) logs: what follows it runs all the same.
    fn check_definition(&self, env: &dyn CommandEnv) -> HandlerResult<()> {
        check_root_name(&self.name)?;
        if self.given && env.contains(&self.decl) {
            return elab_error(format!("'{}' has already been declared", self.decl));
        }
        Ok(())
    }
}

/// The node kind a `syntax` command hands to the definer that wrote it (`elabSyntax` returns it)
/// though no parser of it enters; `None` when one does, or when `elabSyntax` itself stops. The
/// definer goes on with its rule for that kind:
///
/// * Lean refuses the definition of the parser (step S4w, part B, entry S4w-89; real Lean:
///   `p11_refused_own`, `p11_refused_toolchain`);
/// * the definition stands and its attribute is refused, `scoped` outside a namespace, where the
///   definer writes its rule without `scoped` (`rule_unscoped`; entry S4w-92; real Lean:
///   `p11_unscoped_rule`, `p11_unscoped_module`).
pub(crate) fn kind_without_parser(
    env: &dyn CommandEnv,
    stx: &Syntax,
    rule_unscoped: bool,
) -> Option<Name> {
    let read = read_syntax(env, stx).ok()?;
    let left_out = read.check_definition(env).is_err()
        || (rule_unscoped && is_scoped_outside_namespace(&read.attr_kind));
    left_out.then_some(read.kind)
}

/// **An item that is a description is read twice** (step S4w, part B, entry S4w-91). It stands
/// in the definition the command writes as an identifier, the constant's full name
/// (`mkIdentFrom stx c`, `processNullaryOrCat`, `Lean/Elab/Syntax.lean`, line 220), and Lean
/// reads that name again, as a term, where it elaborates the definition `written` (`decl`, lines
/// 481 and 499): a section variable comes before every constant, by any prefix of the name; the
/// definition itself by the whole name only, since the item is a constant and leaves no field
/// where the definition would ([`may_name_local`]; `syntax (name := f) .. f.side ..` takes
/// `f.side`: real Lean, `p11_longer_item`, `p11_longer_abbrev`); and the constants are asked from
/// the definition's namespace on, with the scope's open declarations. Where the answer is not
/// certainly the constant alone, the parser is another one, or Lean refuses the definition: a
/// gap. (An item that is a `Parser` stands there as a name literal, line 229.) Real Lean:
/// `p11_second_use`, `p11_second_own`, `p11_second_hand_own`.
fn check_second_reading(
    env: &dyn CommandEnv,
    written: &Name,
    decl: &Name,
    items: &[Name],
) -> HandlerResult<()> {
    let full = private_to_user_name(decl);
    let (ns, own) = written_definition_local(env.curr_namespace(), written, full);
    let the_constant = |item: &Name| match names_the_constant(env, &ns, item) {
        true => vec![(item.clone(), Vec::new())],
        false => Vec::new(),
    };
    for item in items {
        // `matchAuxRecDecl?` compares the macro scopes too: a name with some and one without
        // are not the same.
        let own_scopes = own.0.has_macro_scopes() == item.has_macro_scopes();
        let own = std::slice::from_ref(&own);
        let other = if own_scopes && may_name_local(&ns, own, item, &the_constant) {
            "the definition itself"
        } else if env.section_variable_may_be(item) {
            "a section variable"
        } else if !names_the_constant(env, &ns, item) {
            "another constant, or several"
        } else {
            continue;
        };
        return not_implemented(format!(
            "the item `{item}` is read again as a term in the definition the command writes, where it may name {other}"
        ));
    }
    Ok(())
}

/// Whether the full name `item` of a constant, read as an identifier in the namespace `ns`, is
/// certainly that constant and no other.
fn names_the_constant(env: &dyn CommandEnv, ns: &Name, item: &Name) -> bool {
    let decls = SecondReading { env, item };
    let found = crate::env::resolve_global_name(&decls, ns, &env.open_decls(), item);
    matches!(found.as_slice(), [(name, fields)] if name == item && fields.is_empty())
}

/// What the second reading of `item` asks: every constant of the environment (the ones the
/// handlers declared too, [`CommandEnv::contains`]), and `item` itself, which the first reading
/// found among the parsers.
///
/// A name Lean may have generated, asked before the constant is found, is noted as the first
/// reading notes it. Not for a private constant: every other name asked then has the private
/// prefix below a namespace, where no declaration puts one.
struct SecondReading<'a> {
    env: &'a dyn CommandEnv,
    item: &'a Name,
}

impl Declarations for SecondReading<'_> {
    fn contains(&self, name: &Name) -> bool {
        let decls = self.env.declarations();
        let found = name == self.item
            || self.env.contains(name)
            || decls.is_some_and(|d| d.contains_decl(name));
        if let (false, false, Some(d)) = (found, is_private_name(self.item), decls) {
            d.note_absent(name, AbsentSite::ParserName);
        }
        found
    }

    fn contains_decl(&self, name: &Name) -> bool {
        self.contains(name)
    }

    fn is_protected(&self, name: &Name) -> bool {
        let decls = self.env.declarations();
        decls.is_some_and(|d| d.is_protected(name))
    }

    fn aliases(&self, alias: &Name, skip_protected: bool) -> Vec<Name> {
        let decls = self.env.declarations();
        decls.map_or_else(Vec::new, |d| d.aliases(alias, skip_protected))
    }

    fn private_candidates(&self, name: &Name) -> Vec<Name> {
        match self.env.declarations() {
            Some(d) => d.private_candidates(name),
            None => vec![mk_private_name(self.env.main_module(), name)],
        }
    }
}

/// `elabSyntax` up to the definition it writes.
fn read_syntax(env: &dyn CommandEnv, stx: &Syntax) -> HandlerResult<SyntaxRead> {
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
    let attr_kind = match attr_kind {
        AttrKind::Scoped(ns) => AttrKind::Scoped(scope_of_declaration(&ns, &name)),
        other => other,
    };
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
    Ok(SyntaxRead {
        cat: cat_id,
        name,
        given: given.is_some(),
        prec,
        prio,
        attr_kind,
        kind,
        decl,
        descr,
    })
}

/// The registration `elabSyntax` makes, with the parser constants the description refers to.
pub fn syntax_registration(
    env: &dyn CommandEnv,
    stx: &Syntax,
) -> HandlerResult<(ParserRegistration, Vec<Name>)> {
    let read = read_syntax(env, stx)?;
    read.check_definition(env)?;
    check_second_reading(env, &read.name, &read.decl, &read.descr.idents)?;
    let SyntaxRead {
        cat,
        given,
        prec,
        prio,
        attr_kind,
        kind,
        decl,
        descr,
        ..
    } = read;
    if given {
        // Step S4t (finding A-F1): the name is taken as free; Lean refuses it when a generator
        // made it (`env::generated`).
        if let Some(d) = env.declarations() {
            d.note_absent(&decl, AbsentSite::DeclName);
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
            cat,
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
    check_root_name(&id)?;
    let decl = decl_name(env, &id, private);
    if env.contains(&decl) {
        return elab_error(format!("'{decl}' has already been declared"));
    }
    check_second_reading(env, &id, &decl, &descr.idents)?;
    // Step S4t (finding A-F1): the name is taken as free (`env::generated`).
    if let Some(d) = env.declarations() {
        d.note_absent(&decl, AbsentSite::DeclName);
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
