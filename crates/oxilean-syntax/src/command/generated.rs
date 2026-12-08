//! **The attribute-registering macros of core** (task 4.4, C-n): `register_simp_attr`,
//! `register_grind_attr`, `register_label_attr`.
//!
//! Each is a `macro` of the toolchain whose expansion declares an extension (`initialize`, no
//! parser effect) and one or more `syntax … : attr` commands that give the new attribute its
//! parser. The expansion is elaborated command by command in the scope the macro is used in
//! ([`super::layer::elaborate_in_sequence`]); every `syntax` command goes through
//! [`super::syntax_cmd::elab_syntax`], whose result is what the grammar dump records.
//!
//! * `register_simp_attr` (`Lean/Meta/Tactic/Simp/RegisterCommand.lean`, lines 16-32): the
//!   attribute `id` with `"<id>" (Parser.Tactic.simpPre <|> Parser.Tactic.simpPost)? unicode(" ←",
//!   " <-")? (prio)?` and the simproc attribute `simpAttrNameToSimprocAttrName id`
//!   (`Lean/Meta/Tactic/Simp/Simproc.lean`, line 423: `simp` gives `simprocAttr`, `seval`
//!   `sevalprocAttr`, any other name `appendAfter "_proc"`) with `"<proc>"
//!   (Parser.Tactic.simpPre <|> Parser.Tactic.simpPost)?`. Both are named
//!   `Parser.Attr.<attribute name>`; the first carries the documentation of the command, the
//!   second the markdown documentation `Simplification procedure`.
//! * `register_grind_attr` (`Lean/Meta/Tactic/Grind/RegisterCommand.lean`, lines 12-27): four
//!   attributes `<id>`, `<id>!`, `<id>?`, `<id>!?`, each `"<text>" (ppSpace
//!   Lean.Parser.Attr.grindMod)?`, named `Lean.Parser.Attr.<id>` with `appendAfter "!"` etc.,
//!   all with the documentation of the command.
//! * `register_label_attr` (`Lean/LabelAttribute.lean`, lines 84-91): `"<id>"` named
//!   `Parser.Attr.<id>`.
//!
//! The names the expansion mentions (`Parser.Tactic.simpPre`, `prio`, `ppSpace`,
//! `Lean.Parser.Attr.grindMod`) are identifiers of a quotation: Lean resolves them where the
//! macro is defined (`quoteSyntax`, `Lean/Elab/Quotation.lean`, lines 114-130) and keeps the
//! parser constants it finds in the identifier (`Preresolved.decl`), because the expansion is
//! elaborated in another namespace (Mathlib's root, where `Parser.Tactic.simpPre` is not a
//! name). The namespace the macro is defined in is the part of its node kind before `_root_`
//! (a `macro (name := _root_.X)` inside a namespace has the kind `<namespace>._root_.X`, see
//! [`super::syntax_cmd`]); the identifiers are resolved there, through the environment's
//! parser-name resolution, which finds exactly the parser constants.
//!
//! The `initialize` parts declare the extensions `ext` and `extProc` (constants that are not
//! parsers) and register no parser; this crate does not track constants that are not
//! parsers, so they are not declared here.

use super::env::CommandEnv;
use super::layer::elaborate_in_sequence;
use super::lit::mk_str_lit;
use super::outcome::{elab_error, HandlerResult, Outcome};
use super::quote::{atom, attr_kind_global};
use super::quote::{ident, null, stx_atom, syntax_command, SyntaxCommandParts};
use super::stx_macros::stx_kinds;
use super::syntax_cmd::elab_syntax;
use crate::name::{Name, NameComponent};
use crate::parser::ParserResolution;
use crate::syntax::{Preresolved, SourceInfo, Syntax};
use std::sync::OnceLock;

struct Kinds {
    register_simp_attr: Name,
    register_grind_attr: Name,
    register_label_attr: Name,
    doc_comment: Name,
    comment_body: Name,
    named_name: Name,
}

fn g_kinds() -> &'static Kinds {
    static CELL: OnceLock<Kinds> = OnceLock::new();
    CELL.get_or_init(|| Kinds {
        register_simp_attr: Name::dotted(
            "Lean.Meta.Simp._root_.Lean.Parser.Command.registerSimpAttr",
        ),
        register_grind_attr: Name::dotted(
            "Lean.Meta.Grind._root_.Lean.Parser.Command.registerGrindAttr",
        ),
        register_label_attr: Name::dotted("Lean._root_.Lean.Parser.Command.registerLabelAttr"),
        doc_comment: Name::dotted("Lean.Parser.Command.docComment"),
        comment_body: Name::dotted("Lean.Parser.Command.commentBody"),
        named_name: Name::dotted("Lean.Parser.Command.namedName"),
    })
}

/// The node kind of `register_simp_attr`.
pub fn register_simp_attr_kind() -> &'static Name {
    &g_kinds().register_simp_attr
}

/// The node kind of `register_grind_attr`.
pub fn register_grind_attr_kind() -> &'static Name {
    &g_kinds().register_grind_attr
}

/// The node kind of `register_label_attr`.
pub fn register_label_attr_kind() -> &'static Name {
    &g_kinds().register_label_attr
}

/// `simpAttrNameToSimprocAttrName` (`Lean/Meta/Tactic/Simp/Simproc.lean`, line 423).
pub fn simp_attr_name_to_simproc_attr_name(attr_name: &Name) -> Name {
    if *attr_name == Name::mk_simple("simp") {
        Name::mk_simple("simprocAttr")
    } else if *attr_name == Name::mk_simple("seval") {
        Name::mk_simple("sevalprocAttr")
    } else {
        attr_name.append_after("_proc")
    }
}

/// The namespace a macro is defined in, from its node kind `<namespace>._root_.<name>`
/// (anonymous when the kind has no `_root_` component).
fn macro_namespace(kind: &Name) -> Name {
    let mut prefix = Name::anonymous();
    for c in kind.components() {
        match c {
            NameComponent::Str("_root_") => return prefix,
            NameComponent::Str(s) => prefix = Name::mk_str(&prefix, s),
            NameComponent::Num(n) => prefix = Name::mk_num(&prefix, n),
        }
    }
    Name::anonymous()
}

/// An identifier of the macro's quotation with the parser constants Lean resolved for it where
/// the macro is defined (module documentation).
fn quoted_ident(env: &dyn CommandEnv, macro_ns: &Name, text: &str) -> Syntax {
    let name = Name::dotted(text);
    let plain = Syntax::ident(SourceInfo::None, text, name.clone(), Vec::new());
    let pre: Vec<Preresolved> = env
        .resolve_parser_name_in(macro_ns, &[], &plain)
        .into_iter()
        .filter_map(|r| match r {
            ParserResolution::Parser { decl_name, .. } => {
                Some(Preresolved::Decl(decl_name, Vec::new()))
            }
            _ => None,
        })
        .collect();
    #[cfg(feature = "instrument-faults")]
    let pre = if super::has_fault(env, super::CommandFault::DropMacroPreresolution) {
        Vec::new()
    } else {
        pre
    };
    Syntax::ident(SourceInfo::None, text, name, pre)
}

/// `` `(stx| $id:ident) ``: `Lean.Parser.Syntax.cat` = `ident optPrecedence`.
fn stx_cat_ident(id: Syntax) -> Syntax {
    Syntax::mk_node(stx_kinds().cat.clone(), vec![id, null(Vec::new())])
}

/// `` `(stx| ($items*)) ``: `Lean.Parser.Syntax.paren` = `"(" many1 stx ")"`.
fn stx_paren(items: Vec<Syntax>) -> Syntax {
    Syntax::mk_node(
        stx_kinds().paren.clone(),
        vec![atom("("), null(items), atom(")")],
    )
}

/// `` `(stx| $p?) ``: `stx_?` = `p "?"`.
fn stx_optional(p: Syntax) -> Syntax {
    Syntax::mk_node(stx_kinds().optional.clone(), vec![p, atom("?")])
}

/// `` `(stx| $p <|> $q) ``: `«stx_<|>_»` = `p " <|> " q`.
fn stx_orelse(p: Syntax, q: Syntax) -> Syntax {
    Syntax::mk_node(stx_kinds().orelse.clone(), vec![p, atom("<|>"), q])
}

/// `` `(stx| unicode($a, $b)) ``: `Lean.Parser.Syntax.unicodeAtom` = `"unicode(" strLit ", "
/// strLit optional(", " &"preserveForPP") ")"`.
fn stx_unicode(a: &str, b: &str) -> Syntax {
    Syntax::mk_node(
        stx_kinds().unicode_atom.clone(),
        vec![
            atom("unicode("),
            mk_str_lit(a),
            atom(","),
            mk_str_lit(b),
            null(Vec::new()),
            atom(")"),
        ],
    )
}

/// `(name := $id)`: `optNamedName` holding `namedName` = `" (" &"name" " := " ident ")"`.
fn named_name(id: Syntax) -> Syntax {
    null(vec![Syntax::mk_node(
        g_kinds().named_name.clone(),
        vec![atom("("), atom("name"), atom(":="), id, atom(")")],
    )])
}

/// `mkMarkdownDocCommentFrom src text` (`Init/Meta/Defs.lean`, line 729): `docComment` =
/// `"/--" commentBody`, the body `text` and `"-/"`.
fn markdown_doc_comment(text: &str) -> Syntax {
    let body = Syntax::mk_node(g_kinds().comment_body.clone(), vec![atom(text), atom("-/")]);
    Syntax::mk_node(g_kinds().doc_comment.clone(), vec![atom("/--"), body])
}

/// The `syntax (name := $name) $items* : attr` command a macro quotes, with `doc` as its
/// optional documentation node.
fn attr_syntax(doc: Syntax, name: Syntax, items: Vec<Syntax>) -> Syntax {
    syntax_command(SyntaxCommandParts {
        doc,
        attrs: null(Vec::new()),
        attr_kind: attr_kind_global(),
        prec: null(Vec::new()),
        name: named_name(name),
        prio: null(Vec::new()),
        items,
        cat: ident("attr"),
    })
}

/// The shape every one of the three commands has: `doc? "register_…_attr" id`.
fn shape(stx: &Syntax, kind: &Name) -> HandlerResult<(Syntax, Name)> {
    if !(stx.is_of_kind(kind) && stx.get_num_args() == 3 && stx.get_arg(2).is_ident()) {
        return elab_error("unsupported syntax");
    }
    Ok((stx.get_arg(0).clone(), stx.get_arg(2).get_id().clone()))
}

/// `mkIdentFrom id (prefix ++ name)`.
fn prefixed_ident(prefix: &str, name: &Name) -> Syntax {
    let full = Name::dotted(prefix).append(name);
    Syntax::mk_ident(full)
}

fn simproc_name(env: &dyn CommandEnv, id: &Name) -> Name {
    #[cfg(feature = "instrument-faults")]
    if super::has_fault(env, super::CommandFault::SimprocNameUnderived) {
        return id.clone();
    }
    #[cfg(not(feature = "instrument-faults"))]
    let _ = env;
    simp_attr_name_to_simproc_attr_name(id)
}

/// The commands `register_simp_attr` expands to (the `initialize` ones left out).
pub fn simp_attr_commands(env: &dyn CommandEnv, stx: &Syntax) -> HandlerResult<Vec<Syntax>> {
    let (doc, id) = shape(stx, register_simp_attr_kind())?;
    let ns = macro_namespace(&stx.get_kind());
    let pre_post = |env: &dyn CommandEnv| {
        stx_optional(stx_paren(vec![stx_orelse(
            stx_cat_ident(quoted_ident(env, &ns, "Parser.Tactic.simpPre")),
            stx_cat_ident(quoted_ident(env, &ns, "Parser.Tactic.simpPost")),
        )]))
    };
    let proc_id = simproc_name(env, &id);
    let attr = attr_syntax(
        doc,
        prefixed_ident("Parser.Attr", &id),
        vec![
            stx_atom(mk_str_lit(&id.to_string())),
            pre_post(env),
            stx_optional(stx_unicode(" ←", " <-")),
            stx_optional(stx_paren(vec![stx_cat_ident(quoted_ident(
                env, &ns, "prio",
            ))])),
        ],
    );
    let proc_attr = attr_syntax(
        null(vec![markdown_doc_comment("Simplification procedure")]),
        prefixed_ident("Parser.Attr", &proc_id),
        vec![stx_atom(mk_str_lit(&proc_id.to_string())), pre_post(env)],
    );
    Ok(vec![attr, proc_attr])
}

/// The commands `register_grind_attr` expands to.
pub fn grind_attr_commands(env: &dyn CommandEnv, stx: &Syntax) -> HandlerResult<Vec<Syntax>> {
    let (doc, id) = shape(stx, register_grind_attr_kind())?;
    let ns = macro_namespace(&stx.get_kind());
    let text = id.to_string();
    Ok(["", "!", "?", "!?"]
        .iter()
        .map(|suffix| {
            attr_syntax(
                doc.clone(),
                prefixed_ident("Lean.Parser.Attr", &id.append_after(suffix)),
                vec![
                    stx_atom(mk_str_lit(&format!("{text}{suffix}"))),
                    stx_optional(stx_paren(vec![
                        stx_cat_ident(quoted_ident(env, &ns, "ppSpace")),
                        stx_cat_ident(quoted_ident(env, &ns, "Lean.Parser.Attr.grindMod")),
                    ])),
                ],
            )
        })
        .collect())
}

/// The commands `register_label_attr` expands to.
pub fn label_attr_commands(_env: &dyn CommandEnv, stx: &Syntax) -> HandlerResult<Vec<Syntax>> {
    let (doc, id) = shape(stx, register_label_attr_kind())?;
    Ok(vec![attr_syntax(
        doc,
        prefixed_ident("Parser.Attr", &id),
        vec![stx_atom(mk_str_lit(&id.to_string()))],
    )])
}

fn elaborate(
    env: &dyn CommandEnv,
    stx: &Syntax,
    commands: fn(&dyn CommandEnv, &Syntax) -> HandlerResult<Vec<Syntax>>,
) -> Outcome {
    match commands(env, stx) {
        Ok(cmds) => elaborate_in_sequence(env, &cmds, &|e, c| elab_syntax(e, c)),
        Err(e) => e.into_outcome(),
    }
}

/// **`register_simp_attr`**: the registrations of the two `syntax … : attr` commands.
pub fn elab_register_simp_attr(env: &dyn CommandEnv, stx: &Syntax) -> Outcome {
    elaborate(env, stx, simp_attr_commands)
}

/// **`register_grind_attr`**: the registrations of the four `syntax … : attr` commands.
pub fn elab_register_grind_attr(env: &dyn CommandEnv, stx: &Syntax) -> Outcome {
    elaborate(env, stx, grind_attr_commands)
}

/// **`register_label_attr`**: the registration of the `syntax … : attr` command.
pub fn elab_register_label_attr(env: &dyn CommandEnv, stx: &Syntax) -> Outcome {
    elaborate(env, stx, label_attr_commands)
}
