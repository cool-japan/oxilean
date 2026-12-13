//! **`match` on syntax quotations** (wave W11, step S4e, entry 1 (a)): which alternative of a
//! `macro_rules`, of a `fun` with quotation patterns or of a `match` on syntax runs for a tree,
//! and what its pattern variables are bound to, as Lean decides it.
//!
//! Lean compiles the alternatives into one decision tree (`Lean/Elab/Quotation.lean`, lines
//! 262-590 at the pinned version): `getHeadInfo` (lines 324-500) says what the first pattern of
//! an alternative checks of the first discriminant (Lean's `HeadCheck`: unconditional,
//! a node's kind and arity, a slice of a null node, or another check) and how every other
//! alternative relates to that check (`onMatch`: covered, uncovered, undecided);
//! `compileStxMatch` (lines 533-582) groups the covered alternatives behind the check as long as
//! no undecided alternative comes between them, moves undecided ones into a nested `match` of
//! the "yes" branch, and floats the right-hand side of such an alternative into a
//! `let_delayed` declaration (`deduplicate`, lines 513-531). This module ports that compiler as
//! Lean wrote it, as an interpreter over the patterns' own trees (as the port's parser reads
//! them where the function is defined), not as a table of known patterns:
//!
//! * the tree is built once ([`SyntaxMatch::compile`]) and run on a discriminant
//!   ([`SyntaxMatch::run`]); it gives the same alternative as Lean's compiled code, including
//!   where Lean's tree differs from trying the alternatives one at a time (a node of a
//!   non-`null` kind is checked by its kind only, never by its arity: `Syntax.isOfKind`, and its
//!   children are read with `Syntax.getArg`, which gives `missing` out of range; an alternative
//!   that disagrees with an earlier head check is left out of that check's "yes" branch);
//! * what Lean decides when it ELABORATES the definition is the [`MatchVerdict`]: a pattern
//!   Lean refuses (a splice at the top of a quotation, an antiquotation term that is neither a
//!   variable nor `_`), an alternative no leaf of the tree reaches ("redundant alternative #i",
//!   an error message only: the definition is still added; real Lean, fixture `mp_redundant`),
//!   and a floated right-hand side that no leaf calls: when it is a quotation or Lean's
//!   "unsupported syntax" throw ([`AltRhs`]), nothing fixes its type, so elaborating the
//!   definition fails (real Lean: "typeclass instance problem is stuck", fixtures `mp_seq`
//!   and `mp_many` for the appended `_ => throw unsupportedSyntax` of `macro_rules`
//!   (`Lean/Elab/MacroRules.lean` `mkMacroRulesFun`) and `mp_float` for a quotation; "don't
//!   know how to synthesize implicit argument", `mp_fun`, for a `fun`'s own
//!   `_ => Macro.throwUnsupported`); for any other right-hand side the outcome is the named
//!   [`MatchVerdict::NotDecided`].

use crate::name::Name;
use crate::syntax::{kinds, Syntax};

/// A discriminant of the compiled tree (an index into the run's discriminant values).
type DVar = usize;

/// How a discriminant introduced by a head check is computed from its parent.
#[derive(Clone, Debug)]
enum DExpr {
    /// One of the values the caller passes.
    Input,
    /// `Syntax.getArg parent i` (`missing` out of range).
    Arg(DVar, usize),
    /// `mkNullNode (parent.getArgs.extract idx (parent.getNumArgs - num_suffix))`.
    Middle(DVar, usize, usize),
    /// `Syntax.getArg parent (parent.getNumArgs - k)`.
    FromEnd(DVar, usize),
}

/// A pattern of an alternative (`getHeadInfo`'s `pat`).
#[derive(Clone, Debug)]
enum Pat {
    /// A syntax quotation; the content of the quotation (`getQuotContent`).
    Quot(Syntax),
    /// `_`.
    Wild,
    /// `x`: binds the discriminant.
    Var(Name),
    /// `x@pat`.
    As(Name, Box<Pat>),
}

/// What a pattern variable is bound to, by the binding Lean generates for it.
#[derive(Clone, Debug)]
enum BindExpr {
    /// `have id := __discr` (also `@TSyntax.mk ks __discr`).
    Stx,
    /// `Option.map … (Syntax.getOptional? __discr)` (`$x?`).
    Optional,
    /// `@TSyntaxArray.mk ks (Syntax.getArgs __discr)` (`$x*`).
    Many,
    /// `@TSepArray.mk ks sep (Syntax.getArgs __discr)` (`$x,*`).
    SepBy,
}

/// One `have` of a right-hand side.
#[derive(Clone, Debug)]
struct Have {
    name: Name,
    expr: BindExpr,
    discr: DVar,
}

/// The value a pattern variable is bound to when an alternative runs.
#[derive(Clone, Debug)]
pub enum Bound {
    /// A syntax tree (`$x`, `$x:k`, `x@…`, `x`).
    Syntax(Syntax),
    /// `$x?`: the optional's content, if there is one.
    Optional(Option<Syntax>),
    /// `$x*`: the repetition's children.
    Many(Vec<Syntax>),
    /// `$x,*`: the children of the separated repetition, separators included
    /// (`TSepArray.elemsAndSeps`).
    SepBy(Vec<Syntax>),
    /// A variable inside `$[…]?`: `none` when the optional is absent.
    SpliceOptional(Option<Box<Bound>>),
    /// A variable inside `$[…]*` or `$[…],*`: one value per element.
    SpliceArray(Vec<Bound>),
}

/// A right-hand side as the compiler transforms it.
#[derive(Clone, Debug)]
enum Rhs {
    /// The alternative's own right-hand side.
    Alt { alt: usize, haves: Vec<Have> },
    /// A call of a floated right-hand side (`rhs vars`), with the `have`s added around it
    /// after it was floated.
    Call { float: usize, haves: Vec<Have> },
    /// The nested `match` that groups undecided alternatives in a "yes" branch.
    Group { discrs: Vec<DVar>, alts: Vec<Alt> },
    /// A group compiled (the body of a floated group).
    Nested(Box<Tree>),
}

/// An alternative: its remaining patterns and its right-hand side.
#[derive(Clone, Debug)]
struct Alt {
    pats: Vec<Pat>,
    rhs: Rhs,
}

/// A floated right-hand side (`let_delayed rhs vars := …`): its body and parameters.
#[derive(Clone, Debug)]
struct Float {
    rhs: Rhs,
}

/// The check a head pattern induces (`HeadCheck`, lines 266-288).
#[derive(Clone, Debug)]
enum Check {
    Unconditional,
    Shape(Vec<Name>, Option<usize>),
    Slice(usize, usize),
    Other(Syntax),
}

/// How a covered alternative is transformed (`MatchResult.covered`'s function).
#[derive(Clone, Debug)]
enum Transform {
    /// `pure`: the head pattern is dropped.
    Pure,
    /// The head pattern is replaced by these patterns.
    Prepend(Vec<Pat>),
    /// `adaptRhs rhsFn ∘ noOpMatchAdaptPats taken`: a binding (if any) and `_` patterns for the
    /// new discriminants of the check taken.
    Adapt(Option<(Name, BindExpr)>, usize),
    /// `x@pat`: the inner transformation, then `have x := __discr`.
    As(Name, Box<Transform>),
}

/// `MatchResult` (lines 290-300).
#[derive(Clone, Debug)]
enum OnMatch {
    Covered(Transform, bool),
    Uncovered,
    Undecided,
}

/// The kind of a splice `$[…]?`, `$[…]*`, `$[…],*`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SpliceKind {
    Optional,
    Many,
    SepBy,
}

/// The run-time test of a head check (`HeadInfo.doMatch`).
#[derive(Clone, Debug)]
enum Test {
    Unconditional,
    /// `Syntax.isOfKind` for one of the kinds (a typed antiquotation).
    KindIn(Vec<Name>),
    /// `Syntax.matchesNull n`.
    Null(usize),
    /// `Syntax.matchesIdent id`.
    Ident(Name),
    /// `Syntax.matchesLit k val`.
    Lit(Name, String),
    /// `Syntax.isOfKind k` (no arity check).
    Kind(Name),
    /// `__discr.getNumArgs ≥ min`.
    AtLeast(usize),
    /// An antiquotation splice: the variables and the auxiliary `match` of one element.
    Splice {
        kind: SpliceKind,
        ids: Vec<Name>,
        inner: Box<SyntaxMatch>,
    },
}

/// What a head pattern says (`HeadInfo`).
#[derive(Clone, Debug)]
enum Head {
    Unconditional(Option<(Name, BindExpr)>),
    AntiquotShape(Vec<Name>, Option<(Name, BindExpr)>),
    Splice(Syntax, SpliceKind, Vec<Name>, Syntax),
    Slice(usize, usize, usize, Vec<Pat>),
    Node {
        quoted: Syntax,
        kind: Name,
        lit: bool,
        ident: bool,
        args: Vec<Pat>,
    },
    As(Name, Box<Head>),
}

/// The compiled tree.
#[derive(Clone, Debug)]
enum Tree {
    /// No alternative left: Lean's "non-exhaustive 'match' (syntax)" and `Syntax.missing`.
    Fail,
    /// The "no" branch of an unconditional check: `doMatch` never builds it (`fun yes _ =>
    /// yes []`), so it is never compiled.
    Unreached,
    /// The first remaining alternative's right-hand side.
    Leaf(Rhs),
    /// A head check on `discr`; on success the new discriminants are computed.
    Test {
        discr: DVar,
        test: Test,
        new: Vec<(DVar, DExpr)>,
        yes: Box<Tree>,
        no: Box<Tree>,
    },
}

/// What Lean decides when it elaborates the definition that holds the `match`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MatchVerdict {
    /// The definition elaborates; the listed alternatives (indices of the patterns given to
    /// [`SyntaxMatch::compile`]) are reported as "redundant alternative #i" (an error message;
    /// the definition is still added).
    Added { redundant: Vec<usize> },
    /// Lean refuses the definition (the reason is Lean's message where the port has it).
    Refused(String),
    /// A case whose outcome the port does not know (named, never guessed).
    NotDecided(String),
}

/// The outcome of running the tree on a discriminant.
#[derive(Clone, Debug)]
pub enum MatchRun {
    /// The alternative `index` (of the patterns given to [`SyntaxMatch::compile`]) runs with
    /// these bindings (innermost last).
    Alt {
        index: usize,
        bindings: Vec<(Name, Bound)>,
    },
    /// An alternative whose right-hand side is Lean's "unsupported syntax" throw runs (the
    /// appended `| _ => throw unsupportedSyntax` of a `macro_rules`, or an [`AltRhs::Throw`]
    /// alternative): Lean then tries the next entry.
    Unsupported,
    /// No alternative at all (`Syntax.missing`).
    NoMatch,
}

/// What the right-hand side of an alternative is, as far as Lean's verdict on the definition
/// depends on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AltRhs {
    /// A syntax quotation (its monad is fixed only by the context).
    Quotation,
    /// Lean's "unsupported syntax" throw (`Macro.throwUnsupported`, `throwUnsupportedSyntax`,
    /// `throw Macro.Exception.unsupportedSyntax`): the next entry is tried.
    Throw,
    /// Anything else.
    Other,
}

/// A planted fault of the interpreter (feature `instrument-faults`).
#[cfg(feature = "instrument-faults")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum MatchFault {
    /// The kind check of a typed antiquotation `$x:k` is dropped (every such pattern is
    /// unconditional).
    TypedKindUnchecked,
}

/// A compiled `match` on syntax quotations. See the [module documentation](self).
#[derive(Clone, Debug)]
pub struct SyntaxMatch {
    tree: Tree,
    defs: Vec<DExpr>,
    floats: Vec<Float>,
    inputs: usize,
    user_alts: usize,
    /// Per alternative (the appended one included): what its right-hand side is.
    rhs: Vec<AltRhs>,
    verdict: MatchVerdict,
}

fn n(s: &str) -> Name {
    Name::dotted(s)
}

/// `Syntax.isQuot` (`Lean/Syntax.lean`, lines 561-564).
fn is_quot(stx: &Syntax) -> bool {
    match stx {
        Syntax::Node(_) => {
            let k = stx.get_kind();
            k.last_str() == Some("quot") || k == n("Lean.Parser.Term.dynamicQuot")
        }
        _ => false,
    }
}

/// `getQuotContent` (`Lean/Syntax.lean`, lines 566-571).
fn quot_content(stx: &Syntax) -> Syntax {
    let stx = if stx.get_num_args() == 1 {
        stx.get_arg(0)
    } else {
        stx
    };
    if stx.is_of_kind(&n("Lean.Parser.Term.dynamicQuot")) {
        stx.get_arg(3).clone()
    } else {
        stx.get_arg(1).clone()
    }
}

fn is_antiquot(stx: &Syntax) -> bool {
    matches!(stx, Syntax::Node(_)) && stx.get_kind().last_str() == Some("antiquot")
}

fn is_antiquots(stx: &Syntax) -> bool {
    is_antiquot(stx)
        || (stx.is_of_kind(kinds::choice())
            && stx.get_num_args() > 0
            && stx.get_args().iter().all(is_antiquot))
}

fn canonical_antiquot(stx: &Syntax) -> &Syntax {
    if stx.is_of_kind(kinds::choice()) {
        stx.get_arg(0)
    } else {
        stx
    }
}

fn is_escaped_antiquot(stx: &Syntax) -> bool {
    !stx.get_arg(1).get_args().is_empty()
}

fn unescape_antiquot(stx: &Syntax) -> Syntax {
    if is_antiquot(stx) {
        let mut nesting = stx.get_arg(1).get_args().to_vec();
        nesting.pop();
        stx.set_arg(1, Syntax::mk_null_node(nesting))
    } else {
        stx.clone()
    }
}

/// `getAntiquotTerm`: an identifier, `_` (a hole), or the term of `$(e)`.
fn antiquot_term(stx: &Syntax) -> AntiTerm {
    let e = if is_antiquot(stx) {
        stx.get_arg(2)
    } else {
        stx.get_arg(3)
    };
    if e.is_ident() {
        AntiTerm::Ident(e.get_id().clone())
    } else if e.is_atom() {
        AntiTerm::Hole
    } else {
        let inner = e.get_arg(1);
        if inner.is_ident() {
            AntiTerm::Ident(inner.get_id().clone())
        } else if inner.is_of_kind(&n("Lean.Parser.Term.hole")) {
            AntiTerm::Hole
        } else {
            AntiTerm::Complex
        }
    }
}

enum AntiTerm {
    Ident(Name),
    Hole,
    Complex,
}

/// `antiquotKind?`: the kind and whether it is a pseudo-kind.
fn antiquot_kind(stx: &Syntax) -> Option<(Name, bool)> {
    if !is_antiquot(stx) {
        return None;
    }
    let k = stx.get_kind().get_prefix();
    if k.last_str() == Some("pseudo") {
        Some((k.get_prefix(), true))
    } else {
        Some((k, false))
    }
}

fn antiquot_kinds(stx: &Syntax) -> Vec<(Name, bool)> {
    if stx.is_of_kind(kinds::choice()) {
        stx.get_args().iter().filter_map(antiquot_kind).collect()
    } else {
        antiquot_kind(stx).into_iter().collect()
    }
}

fn splice_kind_of(k: &Name) -> Option<SpliceKind> {
    match k.to_string().as_str() {
        "optional" => Some(SpliceKind::Optional),
        "many" => Some(SpliceKind::Many),
        "sepBy" => Some(SpliceKind::SepBy),
        _ => None,
    }
}

/// `antiquotSpliceKind?`: `k.antiquot_scope`.
fn antiquot_splice_kind(stx: &Syntax) -> Option<Name> {
    match stx {
        Syntax::Node(_) if stx.get_kind().last_str() == Some("antiquot_scope") => {
            Some(stx.get_kind().get_prefix())
        }
        _ => None,
    }
}

/// `antiquotSuffixSplice?`: `k.antiquot_suffix_splice`.
fn antiquot_suffix_splice(stx: &Syntax) -> Option<Name> {
    match stx {
        Syntax::Node(_) if stx.get_kind().last_str() == Some("antiquot_suffix_splice") => {
            Some(stx.get_kind().get_prefix())
        }
        _ => None,
    }
}

/// `isLitKind` (`Init/Meta/Defs.lean`).
fn is_lit_kind(k: &Name) -> bool {
    ["str", "num", "char", "name", "scientific"]
        .iter()
        .any(|s| *k == Name::mk_simple(s))
}

/// `getAntiquotationIds` (`Lean/Elab/Quotation/Util.lean`, lines 21-29).
fn antiquotation_ids(stx: &Syntax, out: &mut Vec<Name>) -> Result<(), String> {
    let mut todo = vec![stx];
    while let Some(s) = todo.pop() {
        if (is_antiquot(s) || s.is_of_kind(&n("token_antiquot"))) && !is_escaped_antiquot(s) {
            match antiquot_term(s) {
                AntiTerm::Ident(id) => out.push(id),
                AntiTerm::Hole => {}
                AntiTerm::Complex => return Err("complex antiquotation not allowed here".into()),
            }
        }
        let args: &[Syntax] = if s.is_of_kind(kinds::choice()) {
            &s.get_args()[..s.get_num_args().min(1)]
        } else {
            s.get_args()
        };
        todo.extend(args.iter().rev());
    }
    Ok(())
}

/// `getPatternVars` (`Lean/Elab/Quotation/Util.lean`, lines 32-39).
fn pattern_vars(p: &Pat, out: &mut Vec<Name>) -> Result<(), String> {
    match p {
        Pat::Quot(q) => antiquotation_ids(q, out),
        Pat::Wild => Ok(()),
        Pat::Var(x) => {
            out.push(x.clone());
            Ok(())
        }
        Pat::As(x, inner) => {
            pattern_vars(inner, out)?;
            out.push(x.clone());
            Ok(())
        }
    }
}

/// A pattern term as the parser gives it.
fn pat_of_term(t: &Syntax) -> Result<Pat, String> {
    if is_quot(t) {
        return Ok(Pat::Quot(quot_content(t)));
    }
    if t.is_ident() {
        return Ok(Pat::Var(t.get_id().clone()));
    }
    if t.is_of_kind(&n("Lean.Parser.Term.hole")) {
        return Ok(Pat::Wild);
    }
    if t.is_of_kind(&n("Lean.Parser.Term.namedPattern")) && t.get_arg(0).is_ident() {
        return Ok(Pat::As(
            t.get_arg(0).get_id().clone(),
            Box::new(pat_of_term(t.get_arg(3))?),
        ));
    }
    Err("match (syntax) : unexpected pattern kind".into())
}

fn bind_for(kind: SpliceKindOrStx, term: AntiTerm) -> Result<Option<(Name, BindExpr)>, String> {
    match term {
        AntiTerm::Hole => Ok(None),
        AntiTerm::Ident(id) => Ok(Some((id, kind.expr()))),
        AntiTerm::Complex => Err("unsupported antiquotation kind in pattern".into()),
    }
}

#[derive(Clone, Copy)]
enum SpliceKindOrStx {
    Stx,
    Suffix(SpliceKind),
}

impl SpliceKindOrStx {
    fn expr(self) -> BindExpr {
        match self {
            SpliceKindOrStx::Stx => BindExpr::Stx,
            SpliceKindOrStx::Suffix(SpliceKind::Optional) => BindExpr::Optional,
            SpliceKindOrStx::Suffix(SpliceKind::Many) => BindExpr::Many,
            SpliceKindOrStx::Suffix(SpliceKind::SepBy) => BindExpr::SepBy,
        }
    }
}

struct Compiler {
    defs: Vec<DExpr>,
    floats: Vec<Float>,
    /// The alternatives whose right-hand side appears in the elaborated term (`findUsedAlts`):
    /// reached by a leaf or floated.
    used: Vec<bool>,
    #[cfg(feature = "instrument-faults")]
    fault: Option<MatchFault>,
    error: Option<String>,
}

impl Compiler {
    fn fresh(&mut self, e: DExpr) -> DVar {
        self.defs.push(e);
        self.defs.len() - 1
    }

    /// `getHeadInfo` (lines 324-500).
    fn head(&self, pat: &Pat) -> Result<Head, String> {
        let quoted = match pat {
            Pat::Wild => return Ok(Head::Unconditional(None)),
            Pat::Var(x) => return Ok(Head::Unconditional(Some((x.clone(), BindExpr::Stx)))),
            Pat::As(x, inner) => return Ok(Head::As(x.clone(), Box::new(self.head(inner)?))),
            Pat::Quot(q) => q,
        };
        if quoted.is_atom() || quoted.is_of_kind(&n("patternIgnore")) {
            return Ok(Head::Unconditional(None));
        }
        if quoted.is_of_kind(&n("token_antiquot")) {
            return Ok(Head::Unconditional(bind_for(
                SpliceKindOrStx::Stx,
                antiquot_term(quoted),
            )?));
        }
        if is_antiquots(quoted) && !is_escaped_antiquot(canonical_antiquot(quoted)) {
            let kinds = antiquot_kinds(quoted);
            let ks: Vec<Name> = kinds.iter().map(|(k, _)| k.clone()).collect();
            let bind = bind_for(
                SpliceKindOrStx::Stx,
                antiquot_term(canonical_antiquot(quoted)),
            )?;
            let unchecked = canonical_antiquot(quoted).get_arg(3).is_none()
                || kinds.iter().all(|(_, pseudo)| *pseudo);
            #[cfg(feature = "instrument-faults")]
            let unchecked = unchecked || self.fault == Some(MatchFault::TypedKindUnchecked);
            return Ok(if unchecked {
                Head::Unconditional(bind)
            } else {
                Head::AntiquotShape(ks, bind)
            });
        }
        if antiquot_suffix_splice(quoted).is_some() || antiquot_splice_kind(quoted).is_some() {
            return Err("unexpected antiquotation splice".into());
        }
        if quoted.get_num_args() == 1 {
            let first = quoted.get_arg(0);
            if let Some(k) = antiquot_suffix_splice(first) {
                let inner = first.get_arg(0);
                let kind = splice_kind_of(&k)
                    .ok_or_else(|| format!("invalid antiquotation suffix splice kind `{k}`"))?;
                return Ok(Head::Unconditional(bind_for(
                    SpliceKindOrStx::Suffix(kind),
                    antiquot_term(canonical_antiquot(inner)),
                )?));
            }
            if let Some(k) = antiquot_splice_kind(first) {
                let kind = splice_kind_of(&k)
                    .ok_or_else(|| format!("invalid antiquotation splice kind `{k}`"))?;
                let mut ids = Vec::new();
                antiquotation_ids(first, &mut ids)?;
                let contents = first.get_arg(3).get_args().to_vec();
                let pattern = if kind == SpliceKind::Optional || contents.len() != 1 {
                    Syntax::mk_null_node(contents)
                } else {
                    contents[0].clone()
                };
                return Ok(Head::Splice(quoted.clone(), kind, ids, pattern));
            }
        }
        let args = quoted.get_args();
        if let Some(idx) = args
            .iter()
            .position(|a| antiquot_suffix_splice(a).is_some() || antiquot_splice_kind(a).is_some())
        {
            let num_suffix = args.len() - 1 - idx;
            let pats = args
                .iter()
                .enumerate()
                .map(|(i, a)| {
                    if i == idx {
                        Pat::Quot(Syntax::mk_null_node(vec![a.clone()]))
                    } else {
                        Pat::Quot(a.clone())
                    }
                })
                .collect();
            return Ok(Head::Slice(idx, num_suffix, args.len(), pats));
        }
        let quoted = unescape_antiquot(quoted);
        let kind = quoted.get_kind();
        Ok(Head::Node {
            lit: is_lit_kind(&kind),
            ident: quoted.is_ident(),
            args: quoted
                .get_args()
                .iter()
                .map(|a| Pat::Quot(a.clone()))
                .collect(),
            kind,
            quoted,
        })
    }

    /// `HeadInfo.check`.
    fn check_of(head: &Head) -> Check {
        match head {
            Head::Unconditional(_) => Check::Unconditional,
            Head::AntiquotShape(ks, _) => Check::Shape(ks.clone(), None),
            Head::Splice(q, ..) => Check::Other(q.clone()),
            Head::Slice(p, s, ..) => Check::Slice(*p, *s),
            Head::Node {
                quoted,
                kind,
                lit,
                ident,
                args,
            } => {
                if *ident || *lit {
                    Check::Other(quoted.clone())
                } else {
                    Check::Shape(vec![kind.clone()], Some(args.len()))
                }
            }
            Head::As(_, inner) => Self::check_of(inner),
        }
    }

    /// `noOpMatchAdaptPats` (lines 315-318): the number of `_` patterns.
    fn no_op(taken: &Check) -> usize {
        match taken {
            Check::Shape(_, Some(sz)) => *sz,
            Check::Slice(p, s) => p + 1 + s,
            _ => 0,
        }
    }

    /// `HeadInfo.onMatch`.
    fn on_match(head: &Head, taken: &Check) -> OnMatch {
        match head {
            Head::Unconditional(bind) => OnMatch::Covered(
                Transform::Adapt(bind.clone(), Self::no_op(taken)),
                matches!(taken, Check::Unconditional),
            ),
            Head::AntiquotShape(ks, bind) => match taken {
                Check::Shape(ks2, sz) => {
                    if ks2 == ks {
                        OnMatch::Covered(
                            Transform::Adapt(bind.clone(), Self::no_op(taken)),
                            sz.is_none(),
                        )
                    } else {
                        OnMatch::Uncovered
                    }
                }
                _ => OnMatch::Undecided,
            },
            Head::Splice(q, ..) => match taken {
                Check::Other(q2) if q2.struct_eq(q) => OnMatch::Covered(Transform::Pure, true),
                _ => OnMatch::Undecided,
            },
            Head::Slice(p, s, _, pats) => match taken {
                Check::Slice(p2, s2) => {
                    if p2 == p && s2 == s {
                        OnMatch::Covered(Transform::Prepend(pats.clone()), true)
                    } else {
                        OnMatch::Uncovered
                    }
                }
                _ => OnMatch::Undecided,
            },
            Head::Node {
                quoted,
                kind,
                lit,
                ident,
                args,
            } => match taken {
                Check::Other(s2) => {
                    if *ident || *lit {
                        if quoted.struct_eq(s2) {
                            OnMatch::Covered(Transform::Pure, true)
                        } else {
                            OnMatch::Uncovered
                        }
                    } else {
                        OnMatch::Undecided
                    }
                }
                Check::Shape(ks, sz) => {
                    if ks.len() == 1 && ks[0] == *kind && *sz == Some(args.len()) {
                        OnMatch::Covered(Transform::Prepend(args.clone()), true)
                    } else {
                        OnMatch::Uncovered
                    }
                }
                _ => OnMatch::Undecided,
            },
            Head::As(x, inner) => match Self::on_match(inner, taken) {
                OnMatch::Covered(f, exh) => {
                    OnMatch::Covered(Transform::As(x.clone(), Box::new(f)), exh)
                }
                r => r,
            },
        }
    }

    /// The `have`s a transformation adds to a right-hand side, and its new patterns.
    fn apply(f: &Transform, mut alt: Alt, discr: DVar) -> Alt {
        match f {
            Transform::Pure => alt,
            Transform::Prepend(pats) => {
                let mut p = pats.clone();
                p.append(&mut alt.pats);
                alt.pats = p;
                alt
            }
            Transform::Adapt(bind, wild) => {
                let mut p = vec![Pat::Wild; *wild];
                p.append(&mut alt.pats);
                alt.pats = p;
                if let Some((name, expr)) = bind {
                    add_have(&mut alt.rhs, name.clone(), expr.clone(), discr);
                }
                alt
            }
            Transform::As(x, inner) => {
                let mut alt = Self::apply(inner, alt, discr);
                add_have(&mut alt.rhs, x.clone(), BindExpr::Stx, discr);
                alt
            }
        }
    }

    /// `deduplicate` (lines 513-531).
    fn dedup(&mut self, mut alt: Alt) -> Result<Alt, String> {
        if let Rhs::Call { haves, .. } = &alt.rhs {
            if haves.is_empty() {
                return Ok(alt);
            }
        }
        // `getPatternsVars` of the remaining patterns: the parameters of the floated
        // declaration (the run binds them from the path's bindings by name); it refuses a
        // complex antiquotation.
        let mut params = Vec::new();
        for p in &alt.pats {
            pattern_vars(p, &mut params)?;
        }
        if let Some(a) = rhs_alt(&alt.rhs) {
            if let Some(u) = self.used.get_mut(a) {
                *u = true;
            }
        }
        // A floated group: its nested `match` is elaborated inside the `let_delayed`.
        let body = match alt.rhs.clone() {
            Rhs::Group { discrs, alts } => Rhs::Nested(Box::new(self.compile(discrs, alts)?)),
            other => other,
        };
        self.floats.push(Float { rhs: body });
        alt.rhs = Rhs::Call {
            float: self.floats.len() - 1,
            haves: Vec::new(),
        };
        Ok(alt)
    }

    /// `HeadInfo.doMatch`: the test and the new discriminants.
    fn test_of(&mut self, head: &Head, discr: DVar) -> Result<(Test, Vec<DVar>), String> {
        Ok(match head {
            Head::Unconditional(_) => (Test::Unconditional, Vec::new()),
            Head::AntiquotShape(ks, _) => (Test::KindIn(ks.clone()), Vec::new()),
            Head::Splice(_, kind, ids, pattern) => {
                // The auxiliary `match` on one element: `| `($contents) => some … | _ => none`.
                let inner = SyntaxMatch::compile_pats(
                    vec![vec![Pat::Quot(pattern.clone())], vec![Pat::Wild]],
                    false,
                    vec![AltRhs::Other, AltRhs::Other],
                    #[cfg(feature = "instrument-faults")]
                    self.fault,
                );
                (
                    Test::Splice {
                        kind: *kind,
                        ids: ids.clone(),
                        inner: Box::new(inner),
                    },
                    Vec::new(),
                )
            }
            Head::Slice(idx, ns, total, _) => {
                let mut new = Vec::new();
                for i in 0..*idx {
                    new.push(self.fresh(DExpr::Arg(discr, i)));
                }
                new.push(self.fresh(DExpr::Middle(discr, *idx, *ns)));
                for i in 0..*ns {
                    new.push(self.fresh(DExpr::FromEnd(discr, ns - i)));
                }
                (Test::AtLeast(total - 1), new)
            }
            Head::Node {
                quoted,
                kind,
                lit,
                args,
                ..
            } => {
                if *lit {
                    let val = quoted.is_lit(kind).unwrap_or_default().to_owned();
                    (Test::Lit(kind.clone(), val), Vec::new())
                } else {
                    let test = if kind == kinds::null() {
                        Test::Null(args.len())
                    } else if kind == kinds::ident() {
                        Test::Ident(quoted.get_id().clone())
                    } else {
                        Test::Kind(kind.clone())
                    };
                    let new = (0..args.len())
                        .map(|i| self.fresh(DExpr::Arg(discr, i)))
                        .collect();
                    (test, new)
                }
            }
            Head::As(_, inner) => self.test_of(inner, discr)?,
        })
    }

    /// `compileStxMatch` (lines 533-582).
    fn compile(&mut self, discrs: Vec<DVar>, alts: Vec<Alt>) -> Result<Tree, String> {
        let Some((&d0, rest)) = discrs.split_first() else {
            return Ok(match alts.into_iter().next() {
                Some(first) => self.leaf(first.rhs)?,
                None => Tree::Fail,
            });
        };
        let Some(first) = alts.first() else {
            return Ok(Tree::Fail);
        };
        let head0 = self.head(first.pats.first().unwrap_or(&Pat::Wild))?;
        let check = Self::check_of(&head0);
        let mut yes_alts = Vec::new();
        let mut undecided: Vec<Alt> = Vec::new();
        let mut non_exhaustive = Vec::new();
        for alt in alts {
            let head = self.head(alt.pats.first().unwrap_or(&Pat::Wild))?;
            match Self::on_match(&head, &check) {
                OnMatch::Covered(f, exh) => {
                    if undecided.is_empty() {
                        let tail = Alt {
                            pats: alt.pats.get(1..).unwrap_or_default().to_vec(),
                            rhs: alt.rhs.clone(),
                        };
                        yes_alts.push(Self::apply(&f, tail, d0));
                        if !exh {
                            non_exhaustive.push(alt);
                        }
                    } else {
                        let alt = self.dedup(alt)?;
                        undecided.push(alt.clone());
                        non_exhaustive.push(alt);
                    }
                }
                OnMatch::Undecided => {
                    let alt = self.dedup(alt)?;
                    undecided.push(alt.clone());
                    non_exhaustive.push(alt);
                }
                OnMatch::Uncovered => non_exhaustive.push(alt),
            }
        }
        let (test, new) = self.test_of(&head0, d0)?;
        let mut yes_discrs = new.clone();
        yes_discrs.extend_from_slice(rest);
        if !undecided.is_empty() {
            let mut group_discrs = vec![d0];
            group_discrs.extend_from_slice(rest);
            yes_alts.push(Alt {
                pats: vec![Pat::Wild; yes_discrs.len()],
                rhs: Rhs::Group {
                    discrs: group_discrs,
                    alts: undecided,
                },
            });
        }
        let yes = self.compile(yes_discrs, yes_alts)?;
        let no = if matches!(test, Test::Unconditional) {
            Tree::Unreached
        } else {
            self.compile(discrs.clone(), non_exhaustive)?
        };
        let new = new.into_iter().map(|d| (d, self.defs[d].clone())).collect();
        Ok(Tree::Test {
            discr: d0,
            test,
            new,
            yes: Box::new(yes),
            no: Box::new(no),
        })
    }

    /// A leaf: a group is the nested `match` of its alternatives.
    fn leaf(&mut self, rhs: Rhs) -> Result<Tree, String> {
        match rhs {
            Rhs::Group { discrs, alts } => self.compile(discrs, alts),
            Rhs::Alt { alt, .. } => {
                if let Some(u) = self.used.get_mut(alt) {
                    *u = true;
                }
                Ok(Tree::Leaf(rhs))
            }
            Rhs::Call { .. } | Rhs::Nested(_) => Ok(Tree::Leaf(rhs)),
        }
    }
}

fn rhs_alt(rhs: &Rhs) -> Option<usize> {
    match rhs {
        Rhs::Alt { alt, .. } => Some(*alt),
        _ => None,
    }
}

fn add_have(rhs: &mut Rhs, name: Name, expr: BindExpr, discr: DVar) {
    let have = Have { name, expr, discr };
    match rhs {
        Rhs::Alt { haves, .. } | Rhs::Call { haves, .. } => haves.push(have),
        // A group's patterns are `_` and fresh variables: no binding reaches a user's rhs.
        Rhs::Group { .. } | Rhs::Nested(_) => {}
    }
}

/// The floats a tree calls, transitively through the floats' bodies.
fn collect_calls(tree: &Tree, floats: &[Float], called: &mut Vec<bool>) {
    let mut todo = vec![tree];
    while let Some(t) = todo.pop() {
        match t {
            Tree::Fail | Tree::Unreached => {}
            Tree::Leaf(rhs) => mark_rhs(rhs, floats, called),
            Tree::Test { yes, no, .. } => {
                todo.push(yes);
                todo.push(no);
            }
        }
    }
}

fn mark_rhs(rhs: &Rhs, floats: &[Float], called: &mut Vec<bool>) {
    let mut cur = rhs;
    loop {
        match cur {
            Rhs::Call { float, .. } => {
                match called.get_mut(*float) {
                    Some(c) if !*c => *c = true,
                    _ => return,
                }
                match floats.get(*float) {
                    Some(f) => cur = &f.rhs,
                    None => return,
                }
            }
            Rhs::Nested(tree) => return collect_calls(tree, floats, called),
            Rhs::Alt { .. } | Rhs::Group { .. } => return,
        }
    }
}

fn has_fail(tree: &Tree) -> bool {
    let mut todo = vec![tree];
    while let Some(t) = todo.pop() {
        match t {
            Tree::Fail => return true,
            Tree::Unreached => {}
            Tree::Leaf(Rhs::Nested(inner)) => todo.push(inner),
            Tree::Leaf(_) => {}
            Tree::Test { yes, no, .. } => {
                todo.push(yes);
                todo.push(no);
            }
        }
    }
    false
}

impl SyntaxMatch {
    /// Compiles the alternatives of a `match` on syntax with one discriminant: one pattern term
    /// per alternative, in their order, as the port's parser reads them where the function is
    /// defined (a quotation, `_`, a variable or `x@pat`). With `appended`, the alternative
    /// `| _ => no_error_if_unused% throw unsupportedSyntax` that `macro_rules` and `elab_rules`
    /// add after the user's (`mkMacroRulesFun`, `Lean/Elab/MacroRules.lean`) is appended.
    ///
    /// ```
    /// use oxilean_syntax::command::match_syntax::{MatchRun, MatchVerdict, SyntaxMatch};
    /// use oxilean_syntax::syntax::Syntax;
    /// // `| _ => …` alone has no quotation: Lean elaborates it as an ordinary `match`.
    /// let hole = Syntax::mk_node(oxilean_syntax::name::Name::dotted("Lean.Parser.Term.hole"),
    ///     vec![Syntax::mk_atom("_")]);
    /// let m = SyntaxMatch::compile(&[hole], true);
    /// assert!(matches!(m.verdict(), MatchVerdict::NotDecided(_)));
    /// assert!(matches!(m.run(&Syntax::mk_atom("x")), MatchRun::NoMatch));
    /// ```
    pub fn compile(patterns: &[Syntax], appended: bool) -> SyntaxMatch {
        SyntaxMatch::compile_alternatives(patterns, &[], appended)
    }

    /// [`SyntaxMatch::compile`] with what each alternative's right-hand side is (`rhs[i]`;
    /// missing entries are [`AltRhs::Other`]): an [`AltRhs::Throw`] alternative runs as
    /// [`MatchRun::Unsupported`]; a floated right-hand side that no leaf calls makes Lean
    /// refuse the definition when it is a quotation or a throw, whose type nothing else fixes
    /// (real Lean: "typeclass instance problem is stuck", fixtures `mp_seq`, `mp_many`,
    /// `mp_float`; "don't know how to synthesize implicit argument", `mp_fun`), and is
    /// [`MatchVerdict::NotDecided`] for any other right-hand side. The `fun` definitions of a
    /// `CommandElab` or `Macro` end with a throw arm.
    ///
    /// ```
    /// use oxilean_syntax::command::match_syntax::{AltRhs, MatchRun, MatchVerdict, SyntaxMatch};
    /// use oxilean_syntax::name::Name;
    /// use oxilean_syntax::syntax::Syntax;
    /// // `fun | `(foo) => … | _ => Macro.throwUnsupported`: an identifier is an exact check.
    /// let quot = Syntax::mk_node(Name::dotted("Lean.Parser.Term.quot"), vec![
    ///     Syntax::mk_atom("`("), Syntax::mk_ident(Name::mk_simple("foo")), Syntax::mk_atom(")"),
    /// ]);
    /// let hole = Syntax::mk_node(Name::dotted("Lean.Parser.Term.hole"), vec![Syntax::mk_atom("_")]);
    /// let m = SyntaxMatch::compile_alternatives(
    ///     &[quot, hole], &[AltRhs::Quotation, AltRhs::Throw], false);
    /// assert_eq!(m.verdict(), &MatchVerdict::Added { redundant: vec![] });
    /// let foo = Syntax::mk_ident(Name::mk_simple("foo"));
    /// assert!(matches!(m.run(&foo), MatchRun::Alt { index: 0, .. }));
    /// let bar = Syntax::mk_ident(Name::mk_simple("bar"));
    /// assert!(matches!(m.run(&bar), MatchRun::Unsupported));
    /// ```
    pub fn compile_alternatives(
        patterns: &[Syntax],
        rhs: &[AltRhs],
        appended: bool,
    ) -> SyntaxMatch {
        SyntaxMatch::build(
            patterns,
            rhs,
            appended,
            #[cfg(feature = "instrument-faults")]
            None,
        )
    }

    /// [`SyntaxMatch::compile_alternatives`] with a planted fault.
    #[cfg(feature = "instrument-faults")]
    pub fn compile_with_fault(
        patterns: &[Syntax],
        rhs: &[AltRhs],
        appended: bool,
        fault: MatchFault,
    ) -> SyntaxMatch {
        SyntaxMatch::build(patterns, rhs, appended, Some(fault))
    }

    fn build(
        patterns: &[Syntax],
        rhs: &[AltRhs],
        appended: bool,
        #[cfg(feature = "instrument-faults")] fault: Option<MatchFault>,
    ) -> SyntaxMatch {
        let mut pats = Vec::new();
        for p in patterns {
            match pat_of_term(p) {
                Ok(p) => pats.push(vec![p]),
                Err(e) => return SyntaxMatch::refused(e, patterns.len()),
            }
        }
        // `match_syntax.expand`: without any quotation Lean's ordinary `match` runs.
        if !pats.iter().flatten().any(|p| match p {
            Pat::Quot(_) => true,
            Pat::As(_, inner) => matches!(**inner, Pat::Quot(_)),
            _ => false,
        }) {
            return SyntaxMatch::not_decided(
                "no quotation pattern: Lean's ordinary `match` (not ported)",
                patterns.len(),
            );
        }
        let mut flags: Vec<AltRhs> = (0..patterns.len())
            .map(|i| rhs.get(i).copied().unwrap_or(AltRhs::Other))
            .collect();
        if appended {
            pats.push(vec![Pat::Wild]);
            flags.push(AltRhs::Throw);
        }
        let mut m = SyntaxMatch::compile_pats(
            pats,
            appended,
            flags,
            #[cfg(feature = "instrument-faults")]
            fault,
        );
        m.user_alts = patterns.len();
        m
    }

    fn refused(why: String, user_alts: usize) -> SyntaxMatch {
        SyntaxMatch {
            tree: Tree::Fail,
            defs: vec![DExpr::Input],
            floats: Vec::new(),
            inputs: 1,
            user_alts,
            rhs: Vec::new(),
            verdict: MatchVerdict::Refused(why),
        }
    }

    fn not_decided(why: &str, user_alts: usize) -> SyntaxMatch {
        SyntaxMatch {
            verdict: MatchVerdict::NotDecided(why.to_owned()),
            ..SyntaxMatch::refused(String::new(), user_alts)
        }
    }

    /// Compiles alternatives already turned into patterns (several discriminants allowed).
    fn compile_pats(
        pats: Vec<Vec<Pat>>,
        appended: bool,
        rhs: Vec<AltRhs>,
        #[cfg(feature = "instrument-faults")] fault: Option<MatchFault>,
    ) -> SyntaxMatch {
        let total = pats.len();
        let inputs = pats.first().map_or(1, Vec::len);
        let mut c = Compiler {
            defs: vec![DExpr::Input; inputs],
            floats: Vec::new(),
            used: vec![false; total],
            #[cfg(feature = "instrument-faults")]
            fault,
            error: None,
        };
        let alts = pats
            .into_iter()
            .enumerate()
            .map(|(i, p)| Alt {
                pats: p,
                rhs: Rhs::Alt {
                    alt: i,
                    haves: Vec::new(),
                },
            })
            .collect();
        let tree = match c.compile((0..inputs).collect(), alts) {
            Ok(t) => t,
            Err(e) => {
                c.error = Some(e);
                Tree::Fail
            }
        };
        let user = if appended { total - 1 } else { total };
        let verdict = if let Some(e) = c.error.take() {
            MatchVerdict::Refused(e)
        } else if has_fail(&tree) {
            MatchVerdict::NotDecided("non-exhaustive 'match' (syntax)".into())
        } else {
            let mut called = vec![false; c.floats.len()];
            collect_calls(&tree, &c.floats, &mut called);
            let uncalled: Vec<usize> = (0..c.floats.len()).filter(|f| !called[*f]).collect();
            let unfixed = |f: &usize| {
                rhs_alt(&c.floats[*f].rhs).is_some_and(|a| {
                    matches!(rhs.get(a), Some(AltRhs::Throw) | Some(AltRhs::Quotation))
                })
            };
            let throw_uncalled = uncalled.iter().any(unfixed);
            let other_uncalled = uncalled.iter().any(|f| !unfixed(f));
            if other_uncalled {
                MatchVerdict::NotDecided(
                    "a floated right-hand side no leaf calls (its type is never fixed)".into(),
                )
            } else if throw_uncalled {
                MatchVerdict::Refused(
                    "a quotation or `unsupported syntax` throw is floated and never called: its \
                     type is never fixed (\"typeclass instance problem is stuck\", \"don't know how to \
                     synthesize implicit argument\")"
                        .into(),
                )
            } else {
                MatchVerdict::Added {
                    redundant: (0..user).filter(|i| !c.used[*i]).collect(),
                }
            }
        };
        SyntaxMatch {
            tree,
            defs: c.defs,
            floats: c.floats,
            inputs,
            user_alts: user,
            rhs,
            verdict,
        }
    }

    /// What Lean decides when it elaborates the definition.
    pub fn verdict(&self) -> &MatchVerdict {
        &self.verdict
    }

    /// The number of alternatives given to [`SyntaxMatch::compile`].
    pub fn alternatives(&self) -> usize {
        self.user_alts
    }

    /// Runs the compiled tree on one discriminant: the alternative Lean's code runs, with its
    /// bindings. Meaningful when the verdict is [`MatchVerdict::Added`].
    pub fn run(&self, discr: &Syntax) -> MatchRun {
        self.run_all(std::slice::from_ref(discr))
    }

    fn run_all(&self, discrs: &[Syntax]) -> MatchRun {
        let mut vals: Vec<Syntax> = vec![Syntax::Missing; self.defs.len()];
        for (i, d) in discrs.iter().enumerate().take(self.inputs) {
            vals[i] = d.clone();
        }
        self.run_tree(&self.tree, &mut vals, Vec::new())
    }

    fn run_tree(&self, tree: &Tree, vals: &mut [Syntax], mut env: Vec<(Name, Bound)>) -> MatchRun {
        let mut t = tree;
        loop {
            match t {
                Tree::Fail | Tree::Unreached => return MatchRun::NoMatch,
                Tree::Leaf(rhs) => return self.finish(rhs, vals, env),
                Tree::Test {
                    discr,
                    test,
                    new,
                    yes,
                    no,
                } => {
                    let v = vals.get(*discr).cloned().unwrap_or_default();
                    match self.eval_test(test, &v) {
                        Some(binds) => {
                            env.extend(binds);
                            for (d, e) in new {
                                let value = eval_dexpr(e, vals);
                                if let Some(slot) = vals.get_mut(*d) {
                                    *slot = value;
                                }
                            }
                            t = yes;
                        }
                        None => t = no,
                    }
                }
            }
        }
    }

    fn eval_test(&self, test: &Test, v: &Syntax) -> Option<Vec<(Name, Bound)>> {
        let ok = match test {
            Test::Unconditional => true,
            Test::KindIn(ks) => ks.iter().any(|k| v.is_of_kind(k)),
            Test::Null(k) => v.matches_null(*k),
            Test::Ident(id) => v.matches_ident(id),
            Test::Lit(k, val) => v.matches_lit(k, val),
            Test::Kind(k) => v.is_of_kind(k),
            Test::AtLeast(m) => v.get_num_args() >= *m,
            Test::Splice { kind, ids, inner } => return splice(*kind, ids, inner, v),
        };
        ok.then(Vec::new)
    }

    fn finish(&self, rhs: &Rhs, vals: &mut [Syntax], mut env: Vec<(Name, Bound)>) -> MatchRun {
        let mut cur = rhs;
        loop {
            match cur {
                Rhs::Alt { alt, haves } => {
                    // Later `have`s are outer: apply them first.
                    for h in haves.iter().rev() {
                        env.push((h.name.clone(), eval_have(h, vals)));
                    }
                    if matches!(self.rhs.get(*alt), Some(AltRhs::Throw)) {
                        return MatchRun::Unsupported;
                    }
                    return MatchRun::Alt {
                        index: *alt,
                        bindings: env,
                    };
                }
                Rhs::Call { float, haves } => {
                    for h in haves.iter().rev() {
                        env.push((h.name.clone(), eval_have(h, vals)));
                    }
                    match self.floats.get(*float) {
                        Some(f) => cur = &f.rhs,
                        None => return MatchRun::NoMatch,
                    }
                }
                Rhs::Nested(tree) => return self.run_tree(tree, vals, env),
                // A group is compiled into the tree before it is run.
                Rhs::Group { .. } => return MatchRun::NoMatch,
            }
        }
    }
}

fn eval_dexpr(e: &DExpr, vals: &[Syntax]) -> Syntax {
    let get = |d: &DVar| vals.get(*d).cloned().unwrap_or_default();
    match e {
        DExpr::Input => Syntax::Missing,
        DExpr::Arg(d, i) => get(d).get_arg(*i).clone(),
        DExpr::Middle(d, idx, ns) => {
            let p = get(d);
            let args = p.get_args();
            let end = args.len().saturating_sub(*ns);
            Syntax::mk_null_node(args.get(*idx..end).unwrap_or_default().to_vec())
        }
        DExpr::FromEnd(d, k) => {
            let p = get(d);
            let n = p.get_num_args();
            match n.checked_sub(*k) {
                Some(i) => p.get_arg(i).clone(),
                None => Syntax::Missing,
            }
        }
    }
}

fn eval_have(h: &Have, vals: &[Syntax]) -> Bound {
    let v = vals.get(h.discr).cloned().unwrap_or_default();
    match h.expr {
        BindExpr::Stx => Bound::Syntax(v),
        BindExpr::Optional => Bound::Optional(v.get_optional().cloned()),
        BindExpr::Many => Bound::Many(v.get_args().to_vec()),
        BindExpr::SepBy => Bound::SepBy(v.get_args().to_vec()),
    }
}

/// The test of an antiquotation splice (lines 389-433).
fn splice(
    kind: SpliceKind,
    ids: &[Name],
    inner: &SyntaxMatch,
    v: &Syntax,
) -> Option<Vec<(Name, Bound)>> {
    let one = |elem: &Syntax| -> Option<Vec<(Name, Bound)>> {
        match inner.run(elem) {
            MatchRun::Alt { index: 0, bindings } => Some(bindings),
            _ => None,
        }
    };
    let lookup = |bindings: &[(Name, Bound)], id: &Name| -> Bound {
        bindings
            .iter()
            .rev()
            .find(|(n, _)| n == id)
            .map_or(Bound::Syntax(Syntax::Missing), |(_, b)| b.clone())
    };
    match kind {
        SpliceKind::Optional => {
            if v.is_none() {
                return Some(
                    ids.iter()
                        .map(|id| (id.clone(), Bound::SpliceOptional(None)))
                        .collect(),
                );
            }
            let bindings = one(v)?;
            Some(
                ids.iter()
                    .map(|id| {
                        (
                            id.clone(),
                            Bound::SpliceOptional(Some(Box::new(lookup(&bindings, id)))),
                        )
                    })
                    .collect(),
            )
        }
        SpliceKind::Many | SpliceKind::SepBy => {
            let elems: Vec<&Syntax> = if kind == SpliceKind::SepBy {
                v.get_args().iter().step_by(2).collect()
            } else {
                v.get_args().iter().collect()
            };
            let mut per: Vec<Vec<(Name, Bound)>> = Vec::new();
            for e in elems {
                per.push(one(e)?);
            }
            Some(
                ids.iter()
                    .map(|id| {
                        (
                            id.clone(),
                            Bound::SpliceArray(per.iter().map(|b| lookup(b, id)).collect()),
                        )
                    })
                    .collect(),
            )
        }
    }
}

/// The node kind a quotation pattern matches (`getQuotContent`'s kind, as `checkRuleAltKind`
/// reads it); `None` for a pattern that is not a quotation.
///
/// ```
/// use oxilean_syntax::command::match_syntax::quotation_kind;
/// use oxilean_syntax::syntax::Syntax;
/// assert_eq!(quotation_kind(&Syntax::mk_atom("_")), None);
/// ```
pub fn quotation_kind(pattern: &Syntax) -> Option<Name> {
    is_quot(pattern).then(|| quot_content(pattern).get_kind())
}

/// The patterns of a `macro_rules` command (`Lean.Parser.Command.macro_rules`): one entry per
/// pattern group of each `matchAlt` (an alternative `| p₁ | p₂ => rhs` gives two), with the
/// index of its `matchAlt`. Only the first pattern of a group is taken (a `macro_rules`
/// alternative has one).
pub fn macro_rules_patterns(stx: &Syntax) -> Vec<(usize, Syntax)> {
    let mut out = Vec::new();
    let alts = stx.get_arg(5).get_arg(0).get_args();
    for (i, alt) in alts.iter().enumerate() {
        for group in alt.get_arg(1).get_args().iter().step_by(2) {
            out.push((i, group.get_arg(0).clone()));
        }
    }
    out
}
