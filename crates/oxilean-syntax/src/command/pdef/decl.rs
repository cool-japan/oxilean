//! **The handler of declarations** (task 4.5, C-t and C-u): `def`, `abbrev` and the other
//! declarations of `Lean.Parser.Command.declaration`.
//!
//! What Lean's elaborator does with a declaration that matters for the parser:
//!
//! 1. its **name** (`expandDeclId` / `mkDeclName`, `Lean/Elab/DeclUtil.lean`): the name written
//!    in the current namespace, `_root_.x` without it, `private` names in their `_private.<module>.0`
//!    form; a dotted name `A.b` is elaborated inside `namespace A`
//!    (`expandNamespacedDeclaration`, `Lean/Elab/Declaration.lean` lines 90-158);
//! 2. its **type**, written or inferred ([`super::ty`]): only a definition whose type is
//!    `Parser` or `TrailingParser` after its binders is evaluated; a definition of a scalar type
//!    with a literal value is a data constant later parser definitions may name;
//! 3. its **value**, evaluated from the source term ([`super::elab`]) to the record the grammar
//!    dump writes for it (`GD.Walk.classify`: `opaque` with the reason `touchesFn` gives, or the
//!    walked expression with its parameters and references);
//! 4. its **parser attributes** (`@[term_parser]`, `@[command_parser prio]`, … with `scoped` or
//!    `local`): `ParserAttribute.add` for each ([`super::attr`]), each attribute under its own
//!    error handler as in Lean (a rejected attribute is logged, the definition stays).
//!
//! An `instance` is never parser-typed (an instance's type is a class, `Parser` is a
//! structure); `theorem`, `axiom`, `example`, `inductive`, `structure` and `class` declare no
//! parser-typed definition either: they have no parser effect here (their names enter the
//! environment through the context tracker; registering the namespaces of ordinary declarations
//! from source is task 5.2).

use super::super::env::CommandEnv;
use super::super::names::{mk_private_name, name_prefixes, private_to_user_name};
use super::super::outcome::{
    elab_error, not_implemented, Binder, CommandEffect, ConstValue, DeclaredConst, HandlerError,
    HandlerResult, Outcome, ParamDefault, ParserClass, ParserDef, ParserSig, SigParam,
};
use super::attr::{parser_attrs, parser_registrations, verdict_of_other, ParserOfConstant};
use super::descr_val::{descr_value, is_ctor_application};
use super::elab::{tree_deps, Elab, LocalParam, DECL_NAME_TACTIC};
use super::ty::{infer_body, scalar_name, type_of_term, Inferred, ScalarTy, TypeShape};
use crate::env::context::Visibility;
use crate::grammar::{DefRecord, DescrTree, ExprTree, ParamRecord};
use crate::name::Name;
use crate::syntax::lit::{is_nat_lit, is_str_lit};
use crate::syntax::{Preresolved, Syntax, SyntaxIdent};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

struct Kinds {
    declaration: Name,
    definition: Name,
    abbrev: Name,
    decl_val_simple: Name,
    explicit_binder: Name,
    implicit_binder: Name,
    strict_implicit_binder: Name,
    inst_binder: Name,
    binder_default: Name,
    binder_tactic: Name,
    hole: Name,
    private: Name,
    partial: Name,
    tactic_seq: Name,
    tactic_seq1: Name,
    exact: Name,
    decl_name: Name,
    true_val: Name,
    false_val: Name,
    quoted_name: Name,
    structure: Name,
    struct_fields: Name,
    struct_simple_binder: Name,
    initialize: Name,
}

fn kinds() -> &'static Kinds {
    static CELL: OnceLock<Kinds> = OnceLock::new();
    CELL.get_or_init(|| Kinds {
        declaration: Name::dotted("Lean.Parser.Command.declaration"),
        definition: Name::dotted("Lean.Parser.Command.definition"),
        abbrev: Name::dotted("Lean.Parser.Command.abbrev"),
        decl_val_simple: Name::dotted("Lean.Parser.Command.declValSimple"),
        explicit_binder: Name::dotted("Lean.Parser.Term.explicitBinder"),
        implicit_binder: Name::dotted("Lean.Parser.Term.implicitBinder"),
        strict_implicit_binder: Name::dotted("Lean.Parser.Term.strictImplicitBinder"),
        inst_binder: Name::dotted("Lean.Parser.Term.instBinder"),
        binder_default: Name::dotted("Lean.Parser.Term.binderDefault"),
        binder_tactic: Name::dotted("Lean.Parser.Term.binderTactic"),
        hole: Name::dotted("Lean.Parser.Term.hole"),
        private: Name::dotted("Lean.Parser.Command.private"),
        partial: Name::dotted("Lean.Parser.Command.partial"),
        tactic_seq: Name::dotted("Lean.Parser.Tactic.tacticSeq"),
        tactic_seq1: Name::dotted("Lean.Parser.Tactic.tacticSeq1Indented"),
        exact: Name::dotted("Lean.Parser.Tactic.exact"),
        decl_name: Name::dotted("Lean.Parser.Term.declName"),
        true_val: Name::dotted("Lean.Parser.Term.trueVal"),
        false_val: Name::dotted("Lean.Parser.Term.falseVal"),
        quoted_name: Name::dotted("Lean.Parser.Term.quotedName"),
        structure: Name::dotted("Lean.Parser.Command.structure"),
        struct_fields: Name::dotted("Lean.Parser.Command.structFields"),
        struct_simple_binder: Name::dotted("Lean.Parser.Command.structSimpleBinder"),
        initialize: Name::dotted("Lean.Parser.Command.initialize"),
    })
}

/// The node kind of `initialize` / `builtin_initialize`.
pub fn initialize_kind() -> &'static Name {
    &kinds().initialize
}

/// The node kind of declarations.
pub fn declaration_kind() -> &'static Name {
    &kinds().declaration
}

pub use super::attr::DEFAULT_PRIO;

/// The parts of a `def` / `abbrev` the handler reads.
struct DefView<'s> {
    private: bool,
    partial: bool,
    is_unsafe: bool,
    ident: &'s Syntax,
    binders: &'s [Syntax],
    ty: Option<&'s Syntax>,
    /// `declValSimple`: the body and whether `where` declarations follow.
    body: Option<(&'s Syntax, bool)>,
}

fn opt(stx: &Syntax) -> Option<&Syntax> {
    stx.get_args().first()
}

/// Whether a declaration with the optional `visibility` node `vis` gets a private name
/// (`applyVisibility`, `Lean/Elab/DeclModifiers.lean`, line 247: not
/// `Visibility.isInferredPublic`, which in a `module` file outside a `public section` holds only
/// for `public`; [`CommandEnv::infers_public`]).
pub(crate) fn is_private_decl(env: &dyn CommandEnv, vis: &Syntax) -> bool {
    let k = kinds();
    let visibility = match opt(vis) {
        Some(v) if v.is_of_kind(&k.private) => Visibility::Private,
        Some(_) => Visibility::Public,
        None => Visibility::Regular,
    };
    !env.infers_public(visibility)
}

fn read_def<'s>(env: &dyn CommandEnv, stx: &'s Syntax) -> Option<DefView<'s>> {
    let k = kinds();
    let mods = stx.get_arg(0);
    let decl = stx.get_arg(1);
    if !(decl.is_of_kind(&k.definition) || decl.is_of_kind(&k.abbrev)) {
        return None;
    }
    let private = is_private_decl(env, mods.get_arg(2));
    let partial = opt(mods.get_arg(6)).is_some_and(|v| v.is_of_kind(&k.partial));
    let is_unsafe = !mods.get_arg(5).is_none();
    let decl_id = decl.get_arg(1);
    let sig = decl.get_arg(2);
    let val = decl.get_arg(3);
    let body = if val.is_of_kind(&k.decl_val_simple) {
        Some((val.get_arg(1), !val.get_arg(3).is_none()))
    } else {
        None
    };
    // `expandDeclIdCore` (`Lean/Elab/DeclModifiers.lean:298-304`): an identifier in the place
    // of the `declId` node is the name itself, with no universe list (a macro's expansion
    // puts one there: `` `(def $x := $v) `` with `x : ident`); else the node's first child.
    // Step S4v, seventh run (finding B3-F3): before, the anonymous name was read there and
    // the definition was entered under the name of the current namespace.
    let ident = crate::env::context::decl_id_ident(decl_id);
    Some(DefView {
        private,
        partial,
        is_unsafe,
        ident,
        binders: sig.get_arg(0).get_args(),
        ty: opt(sig.get_arg(1)).map(|spec| spec.get_arg(1)),
        body,
    })
}

/// `expandDeclNamespace?` and `mkDeclName`: the namespace the declaration is elaborated in and
/// its full name. An element of a `mutual` block is elaborated in the current namespace whatever
/// its name ([`CommandEnv::mutual_locals`]).
pub fn decl_names(env: &dyn CommandEnv, written: &Name, private: bool) -> (Name, Name) {
    let root = Name::mk_simple("_root_");
    let curr = env.curr_namespace().clone();
    let (ns, full) = if root.is_prefix_of(written) {
        (curr, written.replace_prefix(&root, &Name::anonymous()))
    } else {
        let view = written.extract_macro_scopes();
        // `.str pre shortName` with a non-anonymous prefix: `namespace pre … end pre`.
        let ns = match view.name.view() {
            crate::name::NameView::Str(pre, _)
                if !pre.is_anonymous() && env.mutual_locals().is_none() =>
            {
                curr.append(pre)
            }
            _ => curr.clone(),
        };
        (ns, curr.append(written))
    };
    let full = if private {
        mk_private_name(env.main_module(), &full)
    } else {
        full
    };
    (ns, full)
}

/// One parameter of a definition, read from its binder.
struct BinderParam {
    name: Name,
    binder: Binder,
    shape: TypeShape,
    printed: Option<String>,
    default: Option<ParamDefault>,
}

/// Whether a `binderTactic` is `by exact decl_name%`.
fn is_decl_name_tactic(tac: &Syntax) -> bool {
    let k = kinds();
    if !tac.is_of_kind(&k.tactic_seq) {
        return false;
    }
    let seq1 = tac.get_arg(0);
    if !seq1.is_of_kind(&k.tactic_seq1) {
        return false;
    }
    match seq1.get_arg(0).get_args() {
        [t] => t.is_of_kind(&k.exact) && t.get_arg(1).is_of_kind(&k.decl_name),
        _ => false,
    }
}

/// The type of a parameter given only by its default (`(many := true)`): the type of the
/// default value.
fn default_type(elab: &mut Elab<'_>, v: &Syntax) -> HandlerResult<(TypeShape, Option<String>)> {
    let inferred = infer_body(elab, v)?;
    match inferred {
        Inferred::Shape(TypeShape::Scalar(s)) => {
            Ok((TypeShape::Scalar(s), Some(scalar_name(s).to_owned())))
        }
        Inferred::Shape(other) => not_implemented(format!(
            "a parameter whose type is given by a default of type {other:?}"
        )),
        Inferred::Undecided(r) => not_implemented(r),
    }
}

/// The type of a binder (`binderType`: a null node `[" : " term]`, empty when the type is
/// omitted), as the null node.
fn binder_type(b: &Syntax) -> Option<&Syntax> {
    let t = b.get_arg(2);
    (t.get_num_args() > 0).then_some(t)
}

fn read_binders(elab: &mut Elab<'_>, binders: &[Syntax]) -> HandlerResult<Vec<BinderParam>> {
    let k = kinds();
    let mut out = Vec::new();
    for b in binders {
        let (binder, idents, ty, extra) = if b.is_of_kind(&k.explicit_binder) {
            (
                Binder::Default,
                b.get_arg(1),
                binder_type(b),
                opt(b.get_arg(3)),
            )
        } else if b.is_of_kind(&k.implicit_binder) {
            (Binder::Implicit, b.get_arg(1), binder_type(b), None)
        } else if b.is_of_kind(&k.strict_implicit_binder) {
            (Binder::StrictImplicit, b.get_arg(1), binder_type(b), None)
        } else if b.is_of_kind(&k.inst_binder) {
            return not_implemented("an instance binder on a parser-typed definition");
        } else if b.is_ident() || b.is_of_kind(&k.hole) {
            return not_implemented("a binder without a type on a parser-typed definition");
        } else {
            return not_implemented(format!("a binder of kind {}", b.get_kind()));
        };
        let ty_term = ty.map(|t| t.get_arg(1));
        let default_term = extra.filter(|d| d.is_of_kind(&k.binder_default));
        let tactic = extra.filter(|d| d.is_of_kind(&k.binder_tactic));
        let (shape, printed) = match (ty_term, default_term) {
            (Some(t), _) => type_of_term(elab, t)?,
            (None, Some(d)) => default_type(elab, d.get_arg(1))?,
            (None, None) => {
                return not_implemented("a parameter without a type on a parser-typed definition")
            }
        };
        let names: Vec<Name> = idents
            .get_args()
            .iter()
            .map(|i| {
                if i.is_ident() {
                    i.get_id().erase_macro_scopes()
                } else {
                    Name::anonymous()
                }
            })
            .collect();
        for name in names {
            let default = match (default_term, tactic) {
                (Some(d), _) => {
                    let ty = printed.clone().unwrap_or_default();
                    let v = if shape.is_parser() {
                        elab.parser(d.get_arg(1))?
                    } else {
                        elab.data(d.get_arg(1), &ty)?
                    };
                    Some(ParamDefault::Value(v))
                }
                (None, Some(t)) if is_decl_name_tactic(t.get_arg(2)) => {
                    Some(ParamDefault::Tactic(DECL_NAME_TACTIC.to_owned()))
                }
                (None, Some(_)) => {
                    return not_implemented("an autoParam tactic other than `exact decl_name%`")
                }
                (None, None) => None,
            };
            // The later binders (their defaults) see this parameter.
            elab.params.push(LocalParam {
                name: name.clone(),
                parser: shape.is_parser(),
                ty: printed.clone().unwrap_or_default(),
                shape: shape.clone(),
                binder,
            });
            out.push(BinderParam {
                name,
                binder,
                shape: shape.clone(),
                printed: printed.clone(),
                default,
            });
        }
    }
    Ok(out)
}

/// What a definition is, as far as the parser is concerned.
#[non_exhaustive]
pub enum Classified {
    /// A parser-typed definition, evaluated (shared: it becomes the constant of the effect).
    Parser(Arc<ParserDef>),
    /// A scalar constant with a literal value (`closedScalar`).
    Scalar(ExprTree),
    /// A `ParserDescr` (`trailing: false`) or `TrailingParserDescr` constant whose value is a
    /// constructor application with literal arguments, evaluated (`descr_val`).
    Descr {
        /// Its type is `TrailingParserDescr`.
        trailing: bool,
        /// Its value.
        tree: Arc<DescrTree>,
    },
    /// Mode N: a definition whose value a hand-ported mapping constructor builds
    /// (`def m := mkMapping "…" "…"`): the character mapping.
    Mapping(Arc<crate::grammar::MappingRecord>),
    /// None of these.
    Other,
}

/// The value leaf of a scalar definition with a literal body (`closedScalar`: the value, `sym`
/// the constant).
fn scalar_value(
    elab: &mut Elab<'_>,
    full: &Name,
    s: ScalarTy,
    body: &Syntax,
) -> HandlerResult<Option<ExprTree>> {
    let k = kinds();
    let sym = Some(full.clone());
    if body.is_ident() {
        // `def x : Nat := maxPrec`: the value of the scalar constant named, `sym` this one.
        return Ok(match elab.data(body, scalar_name(s)) {
            Ok(leaf) => resym(leaf, sym),
            Err(_) => None,
        });
    }
    let leaf = match s {
        ScalarTy::Str => is_str_lit(body).map(|v| ExprTree::Str { v, sym }),
        ScalarTy::Nat => is_nat_lit(body)
            .and_then(|n| n.to_u64())
            .map(|v| ExprTree::Nat { v, sym }),
        ScalarTy::Name => {
            if body.is_of_kind(&k.quoted_name) || body.get_kind().to_string() == "name" {
                match elab.data(body, "Lean.Name")? {
                    ExprTree::Name { v, .. } => Some(ExprTree::Name { v, sym }),
                    _ => None,
                }
            } else {
                None
            }
        }
        ScalarTy::Bool => {
            if body.is_of_kind(&k.true_val) || body.is_of_kind(&k.false_val) || body.is_ident() {
                match elab.data(body, "Bool") {
                    Ok(ExprTree::Bool { v, .. }) => Some(ExprTree::Bool { v, sym }),
                    _ => None,
                }
            } else {
                None
            }
        }
    };
    Ok(leaf)
}

/// Binds the binders of a definition without a written result type, for the inference of
/// its type only: a binder this port does not read is a parameter of unknown type (its use
/// decides nothing; a parser-typed result is then read again strictly).
fn bind_loose_binders(elab: &mut Elab<'_>, binders: &[Syntax]) {
    for b in binders {
        let before = elab.params.len();
        if read_binders(elab, std::slice::from_ref(b)).is_err() {
            elab.params.truncate(before);
            let idents: Vec<&Syntax> = if b.is_ident() {
                vec![b]
            } else if b.get_num_args() > 1 {
                b.get_arg(1)
                    .get_args()
                    .iter()
                    .filter(|i| i.is_ident())
                    .collect()
            } else {
                Vec::new()
            };
            for i in idents {
                elab.params.push(LocalParam {
                    name: i.get_id().erase_macro_scopes(),
                    parser: false,
                    ty: String::new(),
                    shape: TypeShape::Other(None),
                    binder: Binder::Default,
                });
            }
        }
    }
}

/// A scalar leaf with another `sym` (`None` for a leaf that is not a scalar).
fn resym(leaf: ExprTree, sym: Option<Name>) -> Option<ExprTree> {
    match leaf {
        ExprTree::Nat { v, .. } => Some(ExprTree::Nat { v, sym }),
        ExprTree::Str { v, .. } => Some(ExprTree::Str { v, sym }),
        ExprTree::Name { v, .. } => Some(ExprTree::Name { v, sym }),
        ExprTree::Bool { v, .. } => Some(ExprTree::Bool { v, sym }),
        _ => None,
    }
}

/// **Classifies and evaluates the definition** `stx` (a `declaration` with a `def` or `abbrev`):
/// its full name and what it is.
///
/// The `unsafe` modifier does not stop the evaluation (step S4h, S-U0): the evaluator reads
/// only a closed set of forms (literals, constructor applications, the toolchain's combinators
/// and constants with values), none of which an `unsafe` body can compile to anything but the
/// value the text denotes; a body with anything else (`unsafeCast`, `ptrAddrUnsafe`, an
/// `implemented_by` function, …) is "not implemented" for any definition, and a constant under
/// a hatch is the driver's gap `TextEvaluationDiffers`. An `unsafe` `ParserDescr` is "not
/// implemented" for another reason, what an item that names it does (step S4w, part B).
pub fn classify_definition(
    env: &dyn CommandEnv,
    stx: &Syntax,
) -> HandlerResult<(Name, Classified)> {
    let classified = classify_definition_text(env, stx);
    let classified = of_template(env, stx, classified)?;
    // The body sees the definition itself and the other elements of its `mutual` block as local
    // declarations, before every constant (step S4v, eighth run; `resolveLocalName`,
    // `Lean/ResolveName.lean:477-636`). The evaluator resolves global names only: a body that
    // can name one of them is not evaluated. A longer name than the definition's own is the
    // constant the evaluator finds for it (`def f := .. f.alts ..`: `p11_longer_body`), if it
    // finds exactly one and Lean cannot have generated a nearer one. Real Lean:
    // `pl_gen_mutpsib` (the element declared after it, where the evaluator took the root constant
    // of the name), `pl_gen_selfpdef` (a recursion Lean refuses).
    #[cfg(feature = "instrument-faults")]
    if super::super::has_fault(env, super::super::CommandFault::PdefLocalsIgnored) {
        return Ok(classified);
    }
    let Some(view) = read_def(env, stx) else {
        return Ok(classified);
    };
    let block = env.mutual_locals();
    let locals =
        crate::env::context::declaration_locals(env.curr_namespace(), stx, block.as_deref());
    let (ns, full) = decl_names(env, view.ident.get_id(), view.private);
    let full = private_to_user_name(&full);
    // Without a written type and with no other element named, a definition the evaluator reads
    // as no parser is none in Lean either: its own local has no parser type to give.
    let own_only: Vec<(Name, Name)> = locals.iter().filter(|(_, f)| *f == full).cloned().collect();
    let other = matches!(classified, (_, Classified::Other));
    let global = |id: &Name| super::elab::the_global_in(env, &ns, id);
    let names = |locals: &[(Name, Name)]| {
        view.body.is_some_and(|(body, _)| {
            crate::env::context::body_may_name_local(&ns, locals, body, &global)
        })
    };
    let in_doubt = if other {
        view.ty.is_none() && locals.len() > own_only.len() && names(&locals)
    } else {
        names(&locals)
    };
    if in_doubt {
        return not_implemented(format!(
            "the body of `{full}` names the definition itself or another element of its `mutual` block"
        ));
    }
    // A name Lean may have generated and would find before the constant the evaluator took leaves
    // the command in doubt, for every identifier of a definition the evaluator gave a value
    // (step S4w, part B, entries S4w-100 and S4w-102). Not asked for the others: no generated
    // constant is a parser or the type of one, so such a definition is none in Lean either.
    if matches!(
        classified,
        (
            _,
            Classified::Parser(_) | Classified::Descr { .. } | Classified::Scalar(_)
        )
    ) {
        for part in view.binders.iter().chain(view.ty) {
            super::elab::note_generated_before(env, &ns, part);
        }
        if let Some((body, _)) = view.body {
            super::elab::note_generated_before(env, &ns, body);
        }
    }
    Ok(classified)
}

/// What becomes of the definition `stx`, read as `classified`, when a macro's template wrote
/// identifiers of it: the evaluator reads an identifier without its macro scopes at the place of
/// the use, and Lean takes the constants recorded with it where the macro is defined
/// ([`template_names_differ`]; step S4w, part B, entry S4w-76; real Lean: `p11_template_body`,
/// `p11_template_type`, `p11_template_type_root`). Where the two are not the same constants, a definition with a
/// parser attribute is not evaluated, and any other one is a constant of which nothing is known:
/// a later command that names it as a parser, or reads its value, says so.
fn of_template(
    env: &dyn CommandEnv,
    stx: &Syntax,
    classified: HandlerResult<(Name, Classified)>,
) -> HandlerResult<(Name, Classified)> {
    let Some(view) = read_def(env, stx) else {
        return classified;
    };
    let registers = !parser_attrs(env, stx).is_empty();
    let unread = matches!(classified, Ok((_, Classified::Other)));
    if (unread && !registers) || matches!(classified, Err(HandlerError::NotImplemented(_))) {
        return classified;
    }
    let (ns, full) = decl_names(env, view.ident.get_id(), view.private);
    let mut parts: Vec<&Syntax> = view.binders.iter().collect();
    parts.extend(view.ty);
    parts.extend(view.body.map(|(body, _)| body));
    if !template_names_differ(env, &ns, &parts) {
        return classified;
    }
    if registers {
        return not_implemented(format!(
            "a parser attribute on `{full}`, whose type or value a macro's template wrote with names that denote other constants where the macro is defined"
        ));
    }
    Ok((full, Classified::Other))
}

/// The constants recorded with an identifier (`Syntax.Preresolved.decl`).
pub(crate) fn recorded_with(id: &SyntaxIdent) -> crate::command::cmd_macro::Denoted {
    let decl = |p: &Preresolved| match p {
        Preresolved::Decl(n, fields) => Some((n.clone(), fields.clone())),
        Preresolved::Namespace(_) => None,
    };
    id.preresolved.iter().filter_map(decl).collect()
}

/// Whether an identifier with macro scopes in `parts` can denote another constant than the
/// evaluator takes for it in the namespace `ns`.
///
/// `resolveName` (`Lean/Elab/Term/TermElabM.lean`) takes a local of the name WITH its scopes, then
/// the constants recorded with the identifier, and only where there are none it resolves the name
/// with its scopes. The evaluator takes a local or a constant of the name without them. The two
/// agree where the recorded constants are the ones found here (both may be none: a local), no
/// constant has the scoped name, and no other identifier of the definition is the same name with
/// other scopes, which the evaluator would take for the same local.
fn template_names_differ(env: &dyn CommandEnv, ns: &Name, parts: &[&Syntax]) -> bool {
    let mut idents = Vec::new();
    for part in parts {
        idents.extend(part.top_down(false).filter_map(|s| match s {
            Syntax::Ident(id) => Some(id),
            _ => None,
        }));
    }
    if !idents.iter().any(|id| id.val.has_macro_scopes()) {
        return false;
    }
    let mut seen: HashMap<Name, &Name> = HashMap::new();
    idents.iter().any(|id| {
        let plain = id.val.erase_macro_scopes();
        if *seen.entry(plain.clone()).or_insert(&id.val) != &id.val {
            return true;
        }
        if !id.val.has_macro_scopes() {
            return false;
        }
        let recorded = recorded_with(id);
        recorded != super::elab::resolve_global_in(env, ns, &plain)
            || (recorded.is_empty() && !super::elab::resolve_global_in(env, ns, &id.val).is_empty())
    })
}

fn classify_definition_text(
    env: &dyn CommandEnv,
    stx: &Syntax,
) -> HandlerResult<(Name, Classified)> {
    let Some(view) = read_def(env, stx) else {
        return Ok((Name::anonymous(), Classified::Other));
    };
    let written = view.ident.get_id().clone();
    let (ns, full) = decl_names(env, &written, view.private);
    #[allow(unused_mut)]
    let mut elab = Elab::new(env, ns, full.clone(), Vec::new());
    #[cfg(feature = "instrument-faults")]
    {
        elab.drop_antiquot =
            super::super::has_fault(env, super::super::CommandFault::PdefDropAntiquot);
    }
    // The type: written (its binders read strictly once it is a parser type), or inferred from
    // the body.
    let written_ty = match &view.ty {
        Some(t) => Some(type_of_term(&elab, t)?),
        None => None,
    };
    // A definition of type `ParserDescr` / `TrailingParserDescr` without binders: its value
    // when it is a constructor application with literal arguments ([`super::descr_val`]); a
    // body without a type ascription is one when it applies a constructor of `ParserDescr`.
    if view.binders.is_empty() {
        let descr_ty = match &written_ty {
            Some((TypeShape::Other(_), Some(p))) if p == "Lean.ParserDescr" => Some(false),
            Some((TypeShape::Other(_), Some(p))) if p == "Lean.TrailingParserDescr" => Some(true),
            Some(_) => None,
            None => match &view.body {
                Some((body, _)) if is_ctor_application(&elab, body)? => Some(false),
                _ => None,
            },
        };
        if let Some(trailing) = descr_ty {
            #[cfg(feature = "instrument-faults")]
            if super::super::has_fault(env, super::super::CommandFault::PdefDescrNotEvaluated) {
                return Ok((full, Classified::Other));
            }
            let Some((body, has_where)) = view.body else {
                return not_implemented("a `ParserDescr` definition by equations or `where`");
            };
            // An item that names an `unsafe` description is a term in the definition the
            // `syntax` command writes: the kernel refuses that definition (step S4w, part B,
            // entry S4w-95; real Lean: `p11_unsafe_item`; an `unsafe` `Parser` stands there as a
            // name literal and is taken, `p11_unsafe_parser`). Asked here and not at the item, which
            // costs a definition Lean takes: an implementation of `@[implemented_by]` for instance
            // (entry S4w-107; `t_import` of `tests/frontend_text_eval_lean.rs`).
            if view.is_unsafe {
                return not_implemented("an `unsafe` `ParserDescr` definition");
            }
            if view.partial || has_where {
                return not_implemented(
                    "a `partial` `ParserDescr` definition or one with `where` declarations",
                );
            }
            let tree = descr_value(&mut elab, body)?;
            return Ok((
                full,
                Classified::Descr {
                    trailing,
                    tree: Arc::new(tree),
                },
            ));
        }
    }
    // A character mapping: a definition without binders of a mapping type (a structure whose
    // fields are `toNormal` and `toSpecial`, `GD.Walk.isMappingType`) or without a type, whose
    // value is a hand-ported mapping constructor applied to string literals (Mathlib's
    // `mkMapping`, `Mathlib/Util/Superscript.lean:50-58`). Any other value of a mapping type
    // needs Lean's evaluator: a named gap.
    if view.binders.is_empty() {
        let mapping_ty = matches!(
            &written_ty,
            Some((TypeShape::Other(_), Some(p))) if elab.is_mapping_type(p)
        );
        #[cfg(feature = "instrument-faults")]
        let skip =
            super::super::has_fault(env, super::super::CommandFault::PdefMappingNotEvaluated);
        #[cfg(not(feature = "instrument-faults"))]
        let skip = false;
        if (mapping_ty || written_ty.is_none()) && !skip {
            let value = match view.body {
                Some((body, false)) if !view.partial => elab.mapping_value(body)?,
                _ => None,
            };
            match value {
                Some(made) => {
                    let mut record = made.mapping;
                    record.name = full.clone();
                    record.module = env.main_module().clone();
                    return Ok((full, Classified::Mapping(Arc::new(record))));
                }
                None if mapping_ty => {
                    return not_implemented(
                        "a definition of a character mapping type whose value is not a ported \
                         mapping constructor (`mkMapping`) applied to two string literals",
                    );
                }
                None => {}
            }
        }
    }
    if let Some((shape, _)) = &written_ty {
        let parser_or_scalar =
            shape.is_parser() || (matches!(shape, TypeShape::Scalar(_)) && view.binders.is_empty());
        if !parser_or_scalar {
            return Ok((full, Classified::Other));
        }
    }
    let Some((body, has_where)) = view.body else {
        // `declValEqns`, `whereStructInst` or a contract: a parser-typed one is not evaluated.
        return match &written_ty {
            Some((shape, _)) if shape.is_parser() => {
                not_implemented("a parser-typed definition by equations or `where`")
            }
            _ => Ok((full, Classified::Other)),
        };
    };
    let (shape, printed) = match written_ty {
        Some(t) => t,
        None => {
            bind_loose_binders(&mut elab, view.binders);
            let inferred = infer_body(&mut elab, body)?;
            elab.params = Vec::new();
            match inferred {
                Inferred::Shape(s) => (s, None),
                Inferred::Undecided(r) => return not_implemented(r),
            }
        }
    };
    let (trailing, result_arity) = match shape {
        TypeShape::Parser { trailing, arity } => (trailing, arity),
        // The kernel refuses a safe definition that uses the constant: its value is not kept.
        TypeShape::Scalar(_) if view.is_unsafe => return Ok((full, Classified::Other)),
        TypeShape::Scalar(s) if view.binders.is_empty() => {
            return Ok(match scalar_value(&mut elab, &full, s, body)? {
                Some(leaf) => (full, Classified::Scalar(leaf)),
                None => (full, Classified::Other),
            });
        }
        _ => return Ok((full, Classified::Other)),
    };
    let mut params = read_binders(&mut elab, view.binders)?;
    // The binders of the type after the definition's own (`def p : Nat → Parser := fun n => …`,
    // [`super::funbind`]): parameters of the record, the variables of the value's `fun`.
    let own = params.len();
    if result_arity > 0 {
        let Some(ty) = &view.ty else {
            return not_implemented(
                "a parser-typed definition whose result type is a function type",
            );
        };
        let arrows = elab.arrow_params(ty)?;
        if arrows.len() != result_arity {
            return not_implemented(
                "a parser-typed definition whose result type is a function type",
            );
        }
        params.extend(arrows.into_iter().map(|a| BinderParam {
            name: a.name,
            binder: a.binder,
            shape: a.shape,
            printed: a.printed,
            default: None,
        }));
    }
    if view.partial {
        return not_implemented("a `partial` parser-typed definition (no value: opaque)");
    }
    if has_where {
        return not_implemented("a parser-typed definition with `where` declarations");
    }
    let sig_params: Vec<SigParam> = params
        .iter()
        .map(|p| SigParam {
            name: p.name.to_string(),
            binder: p.binder,
            parser: p.shape.is_parser(),
            proof: false,
            ty: p.printed.clone().unwrap_or_default(),
            default: p.default.clone(),
        })
        .collect();
    // `ppExpr` of the type: the full name of the type constant without binders; with binders
    // Lean's formatter (not ported, listed before the first run as not computable).
    let type_pp = if params.is_empty() {
        let t = if trailing {
            super::ty::type_consts::trailing_parser()
        } else {
            super::ty::type_consts::parser()
        };
        Some(printed.unwrap_or_else(|| t.to_string()))
    } else {
        None
    };
    let (_, body) = if params.len() > own {
        elab.bind_fun_to_params(body, own)?
    } else {
        (0, body.clone())
    };
    let body = &body;
    let touched = elab.touches(body)?;
    let main_module = env.main_module().clone();
    let blank = DefRecord {
        name: full.clone(),
        form: String::new(),
        trailing: None,
        tree: None,
        params: None,
        body: None,
        reason: None,
        type_pp: None,
        refs: None,
        error: None,
        module: main_module,
        package: String::new(),
        file: String::new(),
        line: None,
        end_line: None,
    };
    let (record, class) = match touched {
        Some(reason) => (
            DefRecord {
                form: "opaque".to_owned(),
                reason: Some(reason),
                type_pp,
                ..blank
            },
            ParserClass::Opaque,
        ),
        None => {
            let tree = elab.parser(body)?;
            let refs = tree_deps(&tree);
            let params_rec: Vec<ParamRecord> = params
                .iter()
                .enumerate()
                .map(|(i, p)| ParamRecord {
                    i: u32::try_from(i).unwrap_or(u32::MAX),
                    name: p.name.to_string(),
                    parser: p.shape.is_parser(),
                    ty: p.printed.clone().unwrap_or_default(),
                })
                .collect();
            (
                DefRecord {
                    form: "expr".to_owned(),
                    params: Some(params_rec),
                    body: Some(tree),
                    refs: Some(refs),
                    ..blank
                },
                ParserClass::Comb,
            )
        }
    };
    let sig = ParserSig {
        name: full.clone(),
        class,
        trailing,
        params: sig_params.into(),
    };
    Ok((
        full,
        Classified::Parser(Arc::new(ParserDef {
            record,
            sig,
            is_unsafe: view.is_unsafe,
        })),
    ))
}

/// The fields of a `structure` / `class` (its own: `extends` adds the parents' fields).
fn structure_fields(decl: &Syntax) -> Option<Vec<Name>> {
    let k = kinds();
    // structure = [structureTk|classTk, declId, optDeclSig, optional extends,
    //              optional ("where" optional ctor structFields), optDeriving]
    if !decl.get_arg(3).is_none() {
        return None;
    }
    let mut out = Vec::new();
    let Some(body) = opt(decl.get_arg(4)).map(|_| decl.get_arg(4)) else {
        return Some(out);
    };
    let Some(fields) = body
        .get_args()
        .iter()
        .find(|a| a.is_of_kind(&k.struct_fields))
    else {
        return Some(out);
    };
    for f in fields.get_arg(0).get_args() {
        if f.is_of_kind(&k.struct_simple_binder) {
            out.push(f.get_arg(1).get_id().erase_macro_scopes());
        } else {
            // `(x y : T)`, `{x : T}`, `[x : T]`: the identifiers.
            for i in f.get_arg(2).get_args().iter().filter(|i| i.is_ident()) {
                out.push(i.get_id().erase_macro_scopes());
            }
        }
    }
    Some(out)
}

/// `GD.Walk.isMappingType` of a structure declared here: its fields are exactly `toNormal` and
/// `toSpecial` (the fields of Mathlib's `Mathlib.Tactic.Superscript.Mapping`; the dump tool's
/// test, not a name of a notation).
fn is_mapping_structure(fields: &[Name]) -> bool {
    fields.len() == 2
        && fields.contains(&Name::mk_simple("toNormal"))
        && fields.contains(&Name::mk_simple("toSpecial"))
}

fn namespaces_of(decl: &Name) -> Vec<Name> {
    let mut v = name_prefixes(decl);
    v.reverse();
    v
}

/// **The handler of `Lean.Parser.Command.declaration`.**
pub fn elab_declaration(env: &dyn CommandEnv, stx: &Syntax) -> Outcome {
    match declaration(env, stx) {
        Ok(o) => o,
        Err(e) => e.into_outcome(),
    }
}

/// A `structure` / `class`: a character mapping type is a constant the evaluator reads.
fn structure_declaration(env: &dyn CommandEnv, stx: &Syntax) -> HandlerResult<Outcome> {
    let decl = stx.get_arg(1);
    let Some(fields) = structure_fields(decl) else {
        return Ok(Outcome::NoParserEffect(CommandEffect::default()));
    };
    if !is_mapping_structure(&fields) {
        return Ok(Outcome::NoParserEffect(CommandEffect::default()));
    }
    let private = is_private_decl(env, stx.get_arg(0).get_arg(2));
    let written = crate::env::context::decl_id_ident(decl.get_arg(1))
        .get_id()
        .clone();
    let (_, full) = decl_names(env, &written, private);
    Ok(Outcome::NoParserEffect(CommandEffect {
        namespaces: namespaces_of(&full),
        constants: vec![DeclaredConst {
            name: full,
            value: ConstValue::MappingType,
        }],
        ..CommandEffect::default()
    }))
}

/// `checkNotAlreadyDeclared declName` (`Lean/Elab/DeclModifiers.lean:29-50`, through
/// `mkDeclName` / `applyVisibility`, `:244-253`) for the name of a parser-typed definition (step
/// S4v, findings B-F3, A-F7): the name exists, its private form exists, or (a private name) its
/// user name exists: Lean refuses the definition and nothing of it enters (the old value of
/// the name stays). A free name is a conclusion from absence
/// ([`crate::env::generated::AbsentSite::ParserDef`]): Lean refuses the generated ones as well
/// (`S.rec`, `instReprU`) and its reserved names (`isReservedName`, `:44-46`), which the
/// predicate of [`crate::env::generated`] turns into the named gap. Only where the declaration
/// set is a lower bound (mode N): mode G reads every parser from Lean's recorded tables, and
/// its constant table is not the environment before the command.
///
/// Step S4v, sixth run (point 3), corrected in the seventh: the refusal is Lean's for certain
/// only where a module of the TOOLCHAIN declares the name (shipped data). The port holds a
/// constant entered from text, of the file or of the summary of a module outside the
/// toolchain (it compiles although `#guard_msgs` swallowed a refusal), whether Lean accepted its declaration or refused it (a field
/// written twice, …), and after a refused first declaration Lean accepts the
/// second: `p` is the second value, `declare_syntax_cat` registers its quotation parser (real
/// Lean: `pl_gen_redeclpfield`, `pl_gen_redeclcat`). So a hit on such a constant is
/// recorded as the named gap ([`crate::env::generated::DoubtRule::Redeclared`], through
/// `Declarations::note_redeclared`) besides the refusal; `pl_gen_pdef2`, `pl_gen_catquot`
/// and `pl_gen_catquotpriv`, where Lean does refuse, are gaps too (the text does not tell
/// the two cases apart), and so are the aliases of `batteries_alias/use/u_gen_priv.lean`
/// and `u_gen_privrev.lean` (the other form of a name of the file; the message is still
/// Lean's refusal). Planted fault `FrontendFault::RedeclaredUnchecked`.
///
/// Step S4v, fourth run: Batteries' `alias` of a description constant runs the same check on
/// its new name (`super::decl_alias`, site
/// [`crate::env::generated::AbsentSite::AliasName`]), and `declare_syntax_cat` on the two
/// constants it declares (`command::category`: the quotation parser `c.quot` and
/// `Lean.Parser.Category.c`, site [`crate::env::generated::AbsentSite::DeclName`]); `site`
/// is the site recorded for a free name.
pub(crate) fn check_not_already_declared(
    env: &dyn CommandEnv,
    full: &Name,
    site: crate::env::generated::AbsentSite,
) -> HandlerResult<()> {
    let Some(decls) = env.declarations().filter(|d| d.is_lower_bound()) else {
        return Ok(());
    };
    // Seventh run of S4v (finding B3-F3): no test of an unread name here. The caller asks
    // only for a name it READ (`declaration`: the identifier of the `declId`, read as
    // `expandDeclIdCore` reads it); the sixth run's return on an anonymous FULL name fired
    // only at the root (inside a namespace the full name of an unread identifier is the
    // namespace).
    let user = crate::command::names::private_to_user_name(full);
    // Sixth run of S4v (point 3), corrected in the seventh: the refusal is certain where a
    // toolchain module declares the name; a constant entered from text is held by the port
    // whether Lean accepted its declaration or refused it, and then Lean accepts THIS one (real Lean:
    // `pl_gen_redeclpfield`, `pl_gen_redeclcat`): the hit is told to the environment, which
    // records the named gap, at every site that calls this function (the alias site too:
    // the tracker names the same gap at a second declaration by Batteries' `alias`).
    let in_doubt = |held: &Name| {
        if !decls.contains_imported(held) {
            decls.note_redeclared(full, held, site);
        }
    };
    if env.contains_new_name(full) {
        in_doubt(full);
        return if user == *full {
            elab_error(format!("'{full}' has already been declared"))
        } else {
            elab_error(format!(
                "private declaration '{user}' has already been declared"
            ))
        };
    }
    let private = mk_private_name(env.main_module(), &user);
    if private != *full && env.contains_new_name(&private) {
        in_doubt(&private);
        return elab_error(format!(
            "a private declaration '{user}' has already been declared"
        ));
    }
    if user != *full && env.contains_new_name(&user) {
        in_doubt(&user);
        return elab_error(format!(
            "a non-private declaration '{user}' has already been declared"
        ));
    }
    decls.note_absent(full, site);
    Ok(())
}

fn declaration(env: &dyn CommandEnv, stx: &Syntax) -> HandlerResult<Outcome> {
    let k = kinds();
    let decl = stx.get_arg(1);
    if decl.is_of_kind(&k.structure) {
        return structure_declaration(env, stx);
    }
    let attrs = parser_attrs(env, stx);
    let Some(view) = read_def(env, stx) else {
        // `theorem`, `instance`, `example`, `opaque`, `axiom`, `inductive`, …: never a
        // parser-typed definition with a value.
        if let Some(a) = attrs.first() {
            return not_implemented(format!(
                "the parser attribute `{}` on a declaration of kind {}",
                a.name,
                decl.get_kind()
            ));
        }
        return Ok(Outcome::NoParserEffect(CommandEffect::default()));
    };
    let (full, classified) = classify_definition(env, stx)?;
    // The one case of an unread name that remains: the `declId` position holds neither an
    // identifier nor a node whose first child is one (a tree after a parse error). Then no
    // declaration name was read and none is asked (the test is on the name READ).
    let name_read = view.ident.is_ident();
    if name_read && !matches!(classified, Classified::Other) {
        // Lean throws at `mkDeclName`, before anything of the definition is elaborated: the
        // error is logged (`withLogging`) and nothing enters, so the state stays the one before
        // the command (not the `sorry` route of a definition whose value fails).
        if let Err(HandlerError::Elab(message)) =
            check_not_already_declared(env, &full, crate::env::generated::AbsentSite::ParserDef)
        {
            return Ok(Outcome::NoParserEffect(CommandEffect {
                errors: vec![message.text],
                ..CommandEffect::default()
            }));
        }
    }
    // `ParserAttribute.add` for each parser attribute, each under its own error handler: the
    // definition stays whatever its attributes make of it.
    let (parsers, errors) = if attrs.is_empty() {
        (Vec::new(), Vec::new())
    } else {
        let parser = match &classified {
            Classified::Parser(def) => ParserOfConstant::Parser(def),
            // A scalar type is a constant other than the four `mkParserOfConstant` accepts.
            Classified::Scalar(_) | Classified::Mapping(_) => ParserOfConstant::Rejected,
            // `mkParserOfConstant` of a description constant compiles it (`compileParserDescr`);
            // the registration of an evaluated description is not ported here.
            Classified::Descr { .. } => ParserOfConstant::Undecided(
                "a parser attribute on a `ParserDescr` definition (its registration from the evaluated description is not ported)".to_owned(),
            ),
            Classified::Other => {
                let (ns, _) = decl_names(env, view.ident.get_id(), view.private);
                verdict_of_other(env, &ns, !view.binders.is_empty(), view.ty)
            }
        };
        parser_registrations(env, &attrs, &full, &parser)?
    };
    match classified {
        Classified::Other => Ok(Outcome::NoParserEffect(CommandEffect {
            errors,
            ..CommandEffect::default()
        })),
        Classified::Scalar(leaf) => Ok(Outcome::NoParserEffect(CommandEffect {
            namespaces: namespaces_of(&full),
            constants: vec![DeclaredConst {
                name: full,
                value: ConstValue::Scalar(leaf),
            }],
            errors,
            ..CommandEffect::default()
        })),
        Classified::Mapping(record) => Ok(Outcome::NoParserEffect(CommandEffect {
            namespaces: namespaces_of(&full),
            constants: vec![DeclaredConst {
                name: full,
                value: ConstValue::Mapping(record),
            }],
            errors,
            ..CommandEffect::default()
        })),
        Classified::Descr { trailing, tree } => Ok(Outcome::NoParserEffect(CommandEffect {
            namespaces: namespaces_of(&full),
            constants: vec![DeclaredConst {
                name: full,
                value: ConstValue::Descr { trailing, tree },
            }],
            errors,
            ..CommandEffect::default()
        })),
        Classified::Parser(def) => {
            let effect = CommandEffect {
                categories: Vec::new(),
                namespaces: namespaces_of(&full),
                constants: vec![DeclaredConst {
                    name: full,
                    value: ConstValue::Parser(def),
                }],
                parsers,
                aliases: Vec::new(),
                errors,
            };
            Ok(if effect.parsers.is_empty() {
                Outcome::NoParserEffect(effect)
            } else {
                Outcome::Registered(effect)
            })
        }
    }
}
