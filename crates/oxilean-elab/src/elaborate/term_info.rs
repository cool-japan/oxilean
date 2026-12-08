//! Recording term, binder and reference information while elaborating (see
//! [`crate::info_tree::terms`]).
//!
//! The recording goes through the info-tree builder of the declaration's [`ElabContext`]
//! ([`ElabContext::set_info_builder`]). The frontend owns the builder; since a declaration is
//! elaborated through [`crate::elab_decl::elaborate_decl`], which takes only the environment and
//! the declaration, the frontend hands the builder over through this module's slot
//! ([`install`], [`armed`]): the declaration-level functions of `elab_decl` `attach` it to the
//! context they create and `detach` it when they are done, which also prints the recorded
//! types.
//!
//! `open` and `close` bracket every node of `elaborate_expr` and
//! `elaborate_with_expected_type`; `enter_binder` and `leave_binder` bracket the scope of a
//! local the source binds.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use oxilean_kernel::{Expr, FVarId, Level, Name};
use oxilean_parse::{Located, Pattern, SurfaceExpr, TokenKind};

use super::types::ElabError;
use crate::context::ElabContext;
use crate::info_tree::{
    BinderData, BinderKind, BinderOrigin, ContextOrigin, InfoData, InfoTree, InfoTreeBuilder,
    LocalContextEntry, NotElaboratedData, RefData, RefTarget, SharedLctx, TermData, TermText,
};
use crate::tactic::trace::faults::{self, TraceFault};

thread_local! {
    static SLOT: RefCell<Vec<InfoTreeBuilder>> = const { RefCell::new(Vec::new()) };
    static ARMED: Cell<bool> = const { Cell::new(false) };
}

/// Hands `builder` to the declarations elaborated next on this thread (the frontend, per
/// command). Builders nest.
pub fn install(builder: InfoTreeBuilder) {
    SLOT.with(|s| s.borrow_mut().push(builder));
}

/// Takes back the builder of [`install`].
pub fn uninstall() -> Option<InfoTreeBuilder> {
    SLOT.with(|s| s.borrow_mut().pop())
}

/// Sets the section variables of the command about to be elaborated (see
/// [`crate::info_tree::SectionLocal`]) on the installed builder: from now on its recorded
/// contexts hold them, until `end_section_header`.
pub fn set_section_context(vars: Vec<crate::info_tree::SectionLocal>) {
    SLOT.with(|s| {
        if let Some(rec) = s.borrow_mut().last_mut().and_then(|b| b.terms_mut()) {
            rec.section_active = !vars.is_empty();
            rec.section_context = vars;
            rec.section_fvars.clear();
            rec.last_lctx = None;
        }
    });
}

/// The header of a theorem is elaborated: its proof's contexts hold the taken section
/// variables only.
pub(crate) fn end_section_header(ctx: &mut ElabContext) {
    if let Some(rec) = recording(ctx).and_then(|b| b.terms_mut()) {
        if rec.section_active {
            rec.section_active = false;
            rec.last_lctx = None;
        }
    }
}

/// Runs `f` with the installed builder available to `attach` (the elaboration of a command;
/// not its recovery, which elaborates it again).
pub fn armed<R>(f: impl FnOnce() -> R) -> R {
    struct Reset(bool);
    impl Drop for Reset {
        fn drop(&mut self) {
            ARMED.with(|a| a.set(self.0));
        }
    }
    let _reset = Reset(ARMED.with(|a| a.replace(true)));
    f()
}

/// Attaches the installed builder to `ctx` (a declaration's fresh context), when one is
/// installed and armed; returns the number of nodes already under its current node.
pub(crate) fn attach(ctx: &mut ElabContext) -> Option<usize> {
    if !ARMED.with(Cell::get) || ctx.info_builder_mut().is_some() {
        return None;
    }
    let builder = SLOT.with(|s| s.borrow_mut().pop())?;
    let from = builder.child_count();
    ctx.set_info_builder(builder);
    Some(from)
}

/// Detaches the builder [`attach`] gave `ctx`, after finishing the nodes recorded since (their
/// solved metavariables substituted, their types printed), and gives it back to the slot.
pub(crate) fn detach(ctx: &mut ElabContext, from: Option<usize>) {
    let Some(from) = from else {
        return;
    };
    let Some(mut builder) = ctx.take_info_builder() else {
        return;
    };
    // Scopes or nodes an error path left open are closed (as the frontend's node is the
    // current one again).
    builder.close_open_terms();
    if builder.records_terms() {
        finish_nodes(ctx, builder.children_from_mut(from));
    }
    install(builder);
}

/// Runs `f` with the installed builder attached to `ctx` (see [`attach`], [`detach`]).
pub(crate) fn with_builder<'e, R>(
    ctx: &mut ElabContext<'e>,
    f: impl FnOnce(&mut ElabContext<'e>) -> R,
) -> R {
    let from = attach(ctx);
    let result = f(ctx);
    detach(ctx, from);
    result
}

/// The builder of `ctx`, when it records terms.
fn recording<'a>(ctx: &'a mut ElabContext) -> Option<&'a mut InfoTreeBuilder> {
    ctx.info_builder_mut().filter(|b| b.records_terms())
}

/// A term node opened by [`open`].
pub(crate) enum OpenTerm {
    /// Nothing recorded (no recording, or a node without a source range).
    Skip,
    /// The node is the one already open at the same range (the expected-type wrapper of the same
    /// surface node, or a notation's expansion): the outer one is closed instead.
    Merged,
    /// A node opened at `depth`.
    Open {
        depth: usize,
        range: (usize, usize),
        chars: (usize, usize),
        expected: Option<Expr>,
    },
}

/// The surface form of a node, as recorded.
pub(crate) fn form_of(e: &SurfaceExpr) -> &'static str {
    match e {
        SurfaceExpr::Sort(_) => "sort",
        SurfaceExpr::Var(_) => "ident",
        SurfaceExpr::App(..) => "app",
        SurfaceExpr::Lam(..) => "fun",
        SurfaceExpr::Pi(..) => "forall",
        SurfaceExpr::Let(..) => "let",
        SurfaceExpr::Lit(_) => "literal",
        SurfaceExpr::Ann(..) => "ascription",
        SurfaceExpr::Hole => "hole",
        SurfaceExpr::Proj(..) => "projection",
        SurfaceExpr::If(..) => "if",
        SurfaceExpr::Match(..) => "match",
        SurfaceExpr::Do(_) => "do",
        SurfaceExpr::Have(..) => "have",
        SurfaceExpr::Suffices(..) => "suffices",
        SurfaceExpr::Show(..) => "show",
        SurfaceExpr::NamedArg(..) => "named argument",
        SurfaceExpr::AnonymousCtor(_) => "anonymous constructor",
        SurfaceExpr::ListLit(_) => "list literal",
        SurfaceExpr::Tuple(_) => "tuple",
        SurfaceExpr::Return(_) => "return",
        SurfaceExpr::StringInterp(_) => "string interpolation",
        SurfaceExpr::Range(..) => "range",
        SurfaceExpr::ByTactic(_) => "by",
        SurfaceExpr::Calc(_) => "calc",
        SurfaceExpr::CalcFrom(..) => "calc",
        SurfaceExpr::MultiMatch(_) => "match",
        SurfaceExpr::LamAlts(_) => "fun",
        SurfaceExpr::LetPattern(_) => "let",
        SurfaceExpr::NestedAction(_) => "nested action",
        SurfaceExpr::Notation(_) => "notation",
    }
}

/// Opens the node of `expr` (elaborated against `expected` when given).
pub(crate) fn open(
    ctx: &mut ElabContext,
    expr: &Located<SurfaceExpr>,
    expected: Option<&Expr>,
) -> OpenTerm {
    if recording(ctx).is_some() && faults::active(TraceFault::TermRecordingSideEffect) {
        let _ = ctx.fresh_fvar_id();
    }
    let Some(builder) = recording(ctx) else {
        return OpenTerm::Skip;
    };
    if expr.span.end <= expr.span.start {
        return OpenTerm::Skip;
    }
    // A sort the frontend made up for a command (the probe of a `variable` command) stands at the
    // whole command: no node.
    if matches!(expr.value, SurfaceExpr::Sort(_) | SurfaceExpr::Hole)
        && builder
            .terms()
            .and_then(|r| r.command_span)
            .is_some_and(|c| c == (expr.span.start, expr.span.end))
    {
        return OpenTerm::Skip;
    }
    let Some(rec) = builder.terms_mut() else {
        return OpenTerm::Skip;
    };
    let mut end = expr.span.end;
    // The parser's span of a bracketed term may run past its closing bracket.
    if matches!(
        expr.value,
        SurfaceExpr::AnonymousCtor(_) | SurfaceExpr::ListLit(_) | SurfaceExpr::Tuple(_)
    ) {
        if let Some(close) = bracket_end(&rec.tokens, expr.span.start) {
            end = end.min(close);
        }
    }
    let chars = widen_over_parens(&rec.tokens, expr.span.start, end);
    let range = (
        rec.positions.char_to_byte(chars.0),
        rec.positions.char_to_byte(chars.1),
    );
    note_binder_names(rec, expr);
    if builder.open_term_range() == Some(range) {
        return OpenTerm::Merged;
    }
    let depth = builder.open_term(range.0, range.1, form_of(&expr.value));
    OpenTerm::Open {
        depth,
        range,
        chars,
        expected: expected.cloned(),
    }
}

/// Closes the node [`open`] opened, with the elaboration's result.
pub(crate) fn close(
    ctx: &mut ElabContext,
    node: OpenTerm,
    expr: &Located<SurfaceExpr>,
    result: &Result<Expr, ElabError>,
) {
    let OpenTerm::Open {
        depth,
        range,
        chars,
        expected,
    } = node
    else {
        return;
    };
    let lctx = snapshot(ctx);
    let form = form_of(&expr.value);
    // Lean's references are the nodes whose value is the local or the constant itself, so the
    // parentheses around a name (`exact (h)`) refer too.
    let mut paren_ref = None;
    let data = match result {
        Ok(e) => {
            if let Some(field) = field_access(ctx, expr, e, chars) {
                record_field(ctx, e, field);
            } else if matches!(expr.value, SurfaceExpr::Var(_) | SurfaceExpr::Proj(..)) {
                let r = record_ref(ctx, expr, e, range);
                if matches!(e, Expr::FVar(_) | Expr::Const(..)) {
                    paren_ref = r;
                }
            }
            let ty = type_of(ctx, e, 0);
            InfoData::TermInfo(Box::new(TermData {
                form,
                expr: e.clone(),
                ty,
                expected,
                lctx,
                text: None,
            }))
        }
        Err(error) => InfoData::NotElaborated(Box::new(NotElaboratedData {
            form,
            cause: error.to_string(),
            lctx,
        })),
    };
    if let Some(builder) = recording(ctx) {
        let parens = builder
            .terms()
            .map(|rec| enclosing_parens(&rec.tokens, chars.0, chars.1, &rec.positions))
            .unwrap_or_default();
        let wrappers: Vec<InfoData> = parens
            .iter()
            .map(|_| match &data {
                InfoData::TermInfo(t) => {
                    let mut t = t.clone();
                    t.form = "paren";
                    InfoData::TermInfo(t)
                }
                InfoData::NotElaborated(n) => {
                    let mut n = n.clone();
                    n.form = "paren";
                    InfoData::NotElaborated(n)
                }
                other => other.clone(),
            })
            .collect();
        builder.close_term(depth, data);
        // Lean has a node for the parentheses around a term (the parser keeps none).
        for (range, wrapper) in parens.iter().zip(wrappers) {
            builder.wrap_last_child(range.0, range.1, wrapper);
        }
        if let Some(r) = paren_ref {
            for range in &parens {
                builder.add_info_leaf(range.0, range.1, InfoData::RefInfo(Box::new(r.clone())));
            }
        }
    }
}

/// The end (characters) of the bracket opened by the token at the character offset `start`.
fn bracket_end(tokens: &[oxilean_parse::Token], start: usize) -> Option<usize> {
    let i = tokens.partition_point(|t| t.span.start < start);
    let open = tokens.get(i).filter(|t| t.span.start == start)?;
    let pair = |k: &TokenKind| match k {
        TokenKind::LAngle => Some(0),
        TokenKind::LBracket => Some(1),
        TokenKind::LParen => Some(2),
        _ => None,
    };
    let closer = |k: &TokenKind| match k {
        TokenKind::RAngle => Some(0),
        TokenKind::RBracket => Some(1),
        TokenKind::RParen => Some(2),
        _ => None,
    };
    let kind = pair(&open.kind)?;
    let mut depth = 0usize;
    for t in &tokens[i..] {
        if pair(&t.kind) == Some(kind) {
            depth += 1;
        } else if closer(&t.kind) == Some(kind) {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(t.span.end);
            }
        }
    }
    None
}

/// The index of the token closing the bracket opened at `i`, when it starts before the
/// character offset `limit`.
fn closing(tokens: &[oxilean_parse::Token], i: usize, limit: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (k, t) in tokens.iter().enumerate().skip(i) {
        if t.span.start >= limit {
            return None;
        }
        match t.kind {
            TokenKind::LParen => depth += 1,
            TokenKind::RParen => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(k);
                }
            }
            _ => {}
        }
    }
    None
}

/// The index of the token opening the bracket closed at `j`, when it starts at or after the
/// character offset `lower`.
fn opening(tokens: &[oxilean_parse::Token], j: usize, lower: usize) -> Option<usize> {
    let mut depth = 0usize;
    for k in (0..=j).rev() {
        if tokens[k].span.start < lower {
            return None;
        }
        match tokens[k].kind {
            TokenKind::RParen => depth += 1,
            TokenKind::LParen => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(k);
                }
            }
            _ => {}
        }
    }
    None
}

/// The character range `(start, end)` of a node widened over the parentheses of its first and
/// last parts: the parser's span of `(p → q) → r` starts at `p`, Lean's node at `(`.
fn widen_over_parens(tokens: &[oxilean_parse::Token], start: usize, end: usize) -> (usize, usize) {
    let (mut start, mut end) = (start, end);
    loop {
        let i = tokens.partition_point(|t| t.span.end <= start);
        let Some(p) = i.checked_sub(1) else {
            break;
        };
        if tokens[p].kind != TokenKind::LParen {
            break;
        }
        match closing(tokens, p, end) {
            Some(c) if tokens[c].span.end <= end => start = tokens[p].span.start,
            _ => break,
        }
    }
    loop {
        let n = tokens.partition_point(|t| t.span.start < end);
        if n >= tokens.len() || tokens[n].kind != TokenKind::RParen {
            break;
        }
        match opening(tokens, n, start) {
            Some(o) if tokens[o].span.start >= start => end = tokens[n].span.end,
            _ => break,
        }
    }
    (start, end)
}

/// The byte ranges of the parentheses directly around the characters `(start, end)`, innermost
/// first.
fn enclosing_parens(
    tokens: &[oxilean_parse::Token],
    start: usize,
    end: usize,
    positions: &oxilean_parse::PositionMap,
) -> Vec<(usize, usize)> {
    let (mut start, mut end) = (start, end);
    let mut out = Vec::new();
    loop {
        let i = tokens.partition_point(|t| t.span.end <= start);
        let Some(p) = i.checked_sub(1) else {
            break;
        };
        let n = tokens.partition_point(|t| t.span.start < end);
        if n >= tokens.len()
            || tokens[p].kind != TokenKind::LParen
            || tokens[n].kind != TokenKind::RParen
            || closing(tokens, p, tokens[n].span.end) != Some(n)
        {
            break;
        }
        start = tokens[p].span.start;
        end = tokens[n].span.end;
        out.push((positions.char_to_byte(start), positions.char_to_byte(end)));
    }
    out
}

/// The byte range of the field name of `expr` when it is a field access `x.f` on a local (Lean's
/// node of the projection is at `f`; the local's own node is `x`'s).
fn field_access(
    ctx: &mut ElabContext,
    expr: &Located<SurfaceExpr>,
    e: &Expr,
    chars: (usize, usize),
) -> Option<(usize, usize)> {
    let SurfaceExpr::Proj(inner, field) = &expr.value else {
        return None;
    };
    // A dotted constant (`Nat.succ`) is one name, not an access.
    if matches!(e, Expr::Const(..)) {
        return None;
    }
    let _ = inner;
    let start = chars.1.checked_sub(field.chars().count())?;
    let rec = recording(ctx)?.terms()?;
    Some((
        rec.positions.char_to_byte(start),
        rec.positions.char_to_byte(chars.1),
    ))
}

/// Records the node of the field name of a field access (elaborated to `e`): the projection
/// function applied, and its reference.
fn record_field(ctx: &mut ElabContext, e: &Expr, range: (usize, usize)) {
    let mut head = e;
    while let Expr::App(f, _) = head {
        head = f;
    }
    let head = head.clone();
    let ty = type_of(ctx, &head, 0);
    let lctx = snapshot(ctx);
    let reference = match &head {
        Expr::Const(name, levels) => {
            let def = recording_ref(ctx).and_then(|r| r.consts.get(&name.to_string()).copied());
            Some(RefData {
                name: name.clone(),
                target: RefTarget::Const { def },
                ty: ctx.env().instantiate_const_type(name, levels),
                ty_text: None,
                doc: None,
            })
        }
        _ => None,
    };
    let Some(builder) = recording(ctx) else {
        return;
    };
    builder.push_info(
        range.0,
        range.1,
        InfoData::TermInfo(Box::new(TermData {
            form: "projection field",
            expr: head,
            ty,
            expected: None,
            lctx,
            text: None,
        })),
    );
    if let Some(r) = reference {
        builder.add_info_leaf(range.0, range.1, InfoData::RefInfo(Box::new(r)));
    }
    builder.close_frame();
}

/// Records the reference the identifier `expr` (elaborated to `e`) makes, as a leaf of its node.
fn record_ref(
    ctx: &mut ElabContext,
    expr: &Located<SurfaceExpr>,
    e: &Expr,
    range: (usize, usize),
) -> Option<RefData> {
    let mut head = e;
    while let Expr::App(f, _) = head {
        head = f;
    }
    let (name, target, ty) = match head {
        Expr::FVar(fvar) if fvar.0 < crate::unify::MVAR_OFFSET => {
            let local = ctx.lookup_fvar(*fvar)?;
            let name = local.name.clone();
            let ty = local.ty.clone();
            // Planted fault (gate G-b): a reference resolved to the outermost local of its name.
            let resolved = if faults::active(TraceFault::TermRefShadowed) {
                ctx.locals()
                    .iter()
                    .find(|l| l.name == name)
                    .map_or(*fvar, |l| l.fvar)
            } else {
                *fvar
            };
            let def = recording_ref(ctx).and_then(|r| r.binder_of.get(&resolved).copied());
            (
                name,
                RefTarget::Local {
                    fvar: resolved,
                    def,
                },
                Some(ty),
            )
        }
        Expr::Const(name, levels) => {
            // Only a name written in the source refers: a projection of a local is a field
            // access, not a constant reference.
            if let SurfaceExpr::Proj(inner, _) = &expr.value {
                if !matches!(inner.value, SurfaceExpr::Var(_) | SurfaceExpr::Proj(..)) {
                    return None;
                }
            }
            let def = recording_ref(ctx).and_then(|r| r.consts.get(&name.to_string()).copied());
            let ty = ctx.env().instantiate_const_type(name, levels);
            (name.clone(), RefTarget::Const { def }, ty)
        }
        _ => return None,
    };
    let data = RefData {
        name,
        target,
        ty,
        ty_text: None,
        doc: None,
    };
    if let Some(builder) = recording(ctx) {
        builder.add_info_leaf(range.0, range.1, InfoData::RefInfo(Box::new(data.clone())));
    }
    Some(data)
}

fn recording_ref<'a>(ctx: &'a mut ElabContext) -> Option<&'a crate::info_tree::TermRecording> {
    recording(ctx).and_then(|b| b.terms())
}

/// The locals of `ctx` as a shared context (the last one again when the locals did not change).
fn snapshot(ctx: &mut ElabContext) -> SharedLctx {
    let same = {
        let locals = ctx.locals();
        ctx.info_builder()
            .and_then(|b| b.terms())
            .and_then(|r| r.last_lctx.clone())
            .filter(|(key, _)| {
                key.len() == locals.len()
                    && key.iter().zip(locals.iter()).all(|(a, b)| *a == b.fvar)
            })
            .map(|(_, last)| last)
    };
    if let Some(last) = same {
        return last;
    }
    let display = ctx
        .info_builder()
        .and_then(|b| b.terms())
        .map(|r| &r.display);
    let lctx: Vec<LocalContextEntry> = ctx
        .locals()
        .iter()
        .filter_map(|l| {
            let name = match display.and_then(|d| d.get(&l.fvar)) {
                Some(None) => return None,
                Some(Some(shown)) => Name::str(shown),
                None => l.name.clone(),
            };
            Some(LocalContextEntry {
                fvar: Some(l.fvar),
                name,
                ty: l.ty.clone(),
                val: l.val.clone(),
                is_user_name: true,
            })
        })
        .collect::<Vec<_>>();
    let lctx = with_section_context(ctx, lctx);
    // Shadowed names show as Lean shows them (`h✝`).
    let shown = crate::tactic::trace::render::display_names(
        &lctx.iter().map(|e| e.name.to_string()).collect::<Vec<_>>(),
    );
    let lctx: SharedLctx = lctx
        .into_iter()
        .zip(shown)
        .map(|(mut e, name)| {
            if name != e.name.to_string() {
                e.name = Name::str(&name);
                e.is_user_name = false;
            }
            e
        })
        .collect::<Vec<_>>()
        .into();
    let key: Vec<FVarId> = ctx.locals().iter().map(|l| l.fvar).collect();
    if let Some(rec) = ctx.info_builder_mut().and_then(|b| b.terms_mut()) {
        rec.last_lctx = Some((key.into(), lctx.clone()));
    }
    lctx
}

/// `lctx` with the section variables of the command's scope in their places, as Lean's context
/// holds them (see [`crate::info_tree::SectionLocal`]): a taken variable is the local that binds
/// it, the others stand for themselves.
fn with_section_context(ctx: &ElabContext, lctx: Vec<LocalContextEntry>) -> Vec<LocalContextEntry> {
    let Some(rec) = ctx
        .info_builder()
        .and_then(|b| b.terms())
        .filter(|r| r.section_active && !r.section_context.is_empty())
    else {
        return lctx;
    };
    let mut used = vec![false; lctx.len()];
    let mut out = Vec::with_capacity(lctx.len() + rec.section_context.len());
    for var in &rec.section_context {
        let bound = var
            .taken
            .then(|| {
                lctx.iter().enumerate().position(|(i, e)| {
                    !used[i]
                        && e.fvar
                            .and_then(|f| rec.section_fvars.get(&f))
                            .is_some_and(|w| *w == var.written)
                })
            })
            .flatten();
        match bound {
            Some(i) => {
                used[i] = true;
                out.push(lctx[i].clone());
            }
            None => out.push(LocalContextEntry {
                fvar: None,
                name: Name::str(&var.shown),
                ty: var.ty.clone(),
                val: None,
                is_user_name: var.shown == var.written,
            }),
        }
    }
    out.extend(
        lctx.into_iter()
            .zip(used)
            .filter(|(_, u)| !u)
            .map(|(e, _)| e),
    );
    out
}

/// The type of `e`, when it follows from the context without solving anything: a local's or a
/// constant's declared type, a literal's, a sort's, an application's from its head's type.
/// `None` otherwise (a `fun`, a `∀`, a `let`, a projection, an unsolved metavariable): no type is
/// invented.
pub(crate) fn type_of(ctx: &ElabContext, e: &Expr, depth: u32) -> Option<Expr> {
    if depth > 64 {
        return None;
    }
    match e {
        Expr::FVar(f) if f.0 >= crate::unify::MVAR_OFFSET => ctx
            .get_meta(f.0 - crate::unify::MVAR_OFFSET)
            .and_then(|v| type_of(ctx, v, depth + 1)),
        Expr::FVar(f) => ctx.lookup_fvar(*f).map(|l| l.ty.clone()),
        Expr::Const(name, levels) => ctx.env().instantiate_const_type(name, levels),
        Expr::Sort(l) => Some(Expr::Sort(Level::succ(l.clone()))),
        Expr::Lit(oxilean_kernel::Literal::Nat(_)) => Some(Expr::Const(Name::str("Nat"), vec![])),
        Expr::Lit(oxilean_kernel::Literal::Str(_)) => {
            Some(Expr::Const(Name::str("String"), vec![]))
        }
        Expr::App(..) => {
            let mut args = Vec::new();
            let mut head = e;
            while let Expr::App(f, a) = head {
                args.push(a.as_ref());
                head = f;
            }
            args.reverse();
            let mut ty = type_of(ctx, head, depth + 1)?;
            for arg in args {
                if !matches!(ty, Expr::Pi(..)) {
                    ty = super::binders::instantiate_solved_metas(ctx, &ty);
                }
                let Expr::Pi(_, _, _, cod) = &ty else {
                    return None;
                };
                ty = oxilean_kernel::instantiate(cod, arg);
            }
            Some(ty)
        }
        _ => None,
    }
}

/// The scope of a recorded binder (see [`enter_binder`]).
pub(crate) struct BinderScope {
    depth: usize,
    fvar: FVarId,
    previous: Option<(usize, usize)>,
    previous_display: Option<Option<String>>,
}

/// Records the binder of `fvar` (just pushed for `name`, written in the source) and opens its
/// scope; returns the scope for [`leave_binder`].
///
/// An anonymous binder (`_`) of a `∀` is the arrow's (`A → B`): Lean's context has no local for
/// it, so it is hidden. One of a `fun` binds what Lean shows as `x✝`.
pub(crate) fn enter_binder(
    ctx: &mut ElabContext,
    name: &str,
    fvar: FVarId,
    origin: BinderOrigin,
    kind: BinderKind,
) -> Option<BinderScope> {
    let anonymous = name == "_";
    let rec = recording(ctx)?.terms_mut()?;
    // The elaborator reuses free variables: how this one shows is set for its scope only.
    let previous_display = if anonymous {
        let shown = match origin {
            BinderOrigin::Forall => None,
            _ => Some("x\u{271d}".to_string()),
        };
        rec.display.insert(fvar, shown)
    } else {
        rec.display.remove(&fvar)
    };
    let shown_name = if anonymous && origin != BinderOrigin::Forall {
        Name::str("x\u{271d}")
    } else {
        Name::str(name)
    };
    let local = ctx.lookup_fvar(fvar)?;
    let entry = LocalContextEntry {
        fvar: Some(fvar),
        name: shown_name.clone(),
        ty: local.ty.clone(),
        val: local.val.clone(),
        is_user_name: !anonymous,
    };
    let ty = local.ty.clone();
    // The context before the binder: the snapshot without the local just pushed.
    let before: SharedLctx = {
        let all = snapshot(ctx);
        all.iter()
            .filter(|e| e.fvar != Some(fvar))
            .cloned()
            .collect::<Vec<_>>()
            .into()
    };
    let builder = recording(ctx)?;
    let rec = builder.terms_mut()?;
    let range = rec.name_ranges.get(&(name.as_ptr() as usize)).copied();
    // A section variable the declaration takes: its binder is in its `variable` command.
    let section = match (range, origin) {
        (None, BinderOrigin::Fun | BinderOrigin::Forall) => rec.section_vars.get(name).copied(),
        _ => None,
    };
    if section.is_some() {
        rec.section_fvars.insert(fvar, name.to_string());
        rec.last_lctx = None;
    }
    let previous = match range.or(section) {
        Some(range) => {
            rec.binder_hist.insert(fvar, range);
            rec.binder_of.insert(fvar, range)
        }
        None => rec.binder_of.remove(&fvar),
    };
    if let Some(range) = range {
        builder.add_info_leaf(
            range.0,
            range.1,
            InfoData::BinderInfo(Box::new(BinderData {
                name: shown_name,
                fvar: Some(fvar),
                ty: Some(ty),
                kind,
                origin,
                pattern: false,
                lctx: before,
                ty_text: None,
                printers_agree: false,
            })),
        );
    }
    let depth = builder.open_scope(None, vec![entry], ContextOrigin::Binder);
    Some(BinderScope {
        depth,
        fvar,
        previous,
        previous_display,
    })
}

/// Elaborates the written type `ty` of the binder `name`. When it fails, the binder is still
/// recorded (as Lean records a binder whose type has an error), with no type: the elaborator
/// stops there and no local is bound.
pub(crate) fn binder_type(
    ctx: &mut ElabContext,
    ty: &Located<SurfaceExpr>,
    name: &str,
    origin: BinderOrigin,
    kind: BinderKind,
) -> Result<Expr, ElabError> {
    let result = super::functions::elaborate_expr(ctx, ty);
    if result.is_err() {
        record_untyped_binder(ctx, name, origin, kind);
    }
    result
}

fn record_untyped_binder(
    ctx: &mut ElabContext,
    name: &str,
    origin: BinderOrigin,
    kind: BinderKind,
) {
    let lctx = snapshot(ctx);
    let Some(builder) = recording(ctx) else {
        return;
    };
    let Some(range) = builder
        .terms()
        .and_then(|r| r.name_ranges.get(&(name.as_ptr() as usize)).copied())
    else {
        return;
    };
    let anonymous = name == "_";
    builder.add_info_leaf(
        range.0,
        range.1,
        InfoData::BinderInfo(Box::new(BinderData {
            name: if anonymous && origin != BinderOrigin::Forall {
                Name::str("x\u{271d}")
            } else {
                Name::str(name)
            },
            fvar: None,
            ty: None,
            kind,
            origin,
            pattern: false,
            lctx,
            ty_text: None,
            printers_agree: false,
        })),
    );
}

/// Closes the scope [`enter_binder`] opened.
pub(crate) fn leave_binder(ctx: &mut ElabContext, scope: Option<BinderScope>) {
    let Some(scope) = scope else {
        return;
    };
    let Some(builder) = recording(ctx) else {
        return;
    };
    builder.close_scope(scope.depth);
    if let Some(rec) = builder.terms_mut() {
        match scope.previous {
            Some(range) => rec.binder_of.insert(scope.fvar, range),
            None => rec.binder_of.remove(&scope.fvar),
        };
        match scope.previous_display {
            Some(shown) => rec.display.insert(scope.fvar, shown),
            None => rec.display.remove(&scope.fvar),
        };
    }
}

/// The recorded kind of a parsed binder kind.
pub(crate) fn binder_kind(kind: &oxilean_parse::BinderKind) -> BinderKind {
    match kind {
        oxilean_parse::BinderKind::Default => BinderKind::Explicit,
        oxilean_parse::BinderKind::Implicit => BinderKind::Implicit,
        oxilean_parse::BinderKind::StrictImplicit => BinderKind::StrictImplicit,
        oxilean_parse::BinderKind::Instance => BinderKind::Instance,
    }
}

/// Records the variables of the patterns `patterns` (of a `match` or a pattern `fun`) as pattern
/// binders. OxiLean does not elaborate patterns (no match compilation), so they get no local and
/// no type; their names and ranges are what the source writes.
pub(crate) fn record_pattern_binders(ctx: &mut ElabContext, patterns: &[&Located<Pattern>]) {
    if recording(ctx).is_none() {
        return;
    }
    let mut vars = Vec::new();
    for p in patterns {
        pattern_vars(ctx, p, p, &mut vars);
    }
    let before = snapshot(ctx);
    let Some(builder) = recording(ctx) else {
        return;
    };
    let mut ranges = Vec::new();
    if let Some(rec) = builder.terms() {
        for (name, span) in vars {
            let b = rec.positions.span_to_bytes(&span);
            ranges.push((name, (b.start, b.end)));
        }
    }
    for (name, range) in ranges {
        builder.add_info_leaf(
            range.0,
            range.1,
            InfoData::BinderInfo(Box::new(BinderData {
                name: Name::str(&name),
                fvar: None,
                ty: None,
                kind: BinderKind::Explicit,
                origin: BinderOrigin::Pattern,
                pattern: true,
                lctx: before.clone(),
                ty_text: None,
                printers_agree: false,
            })),
        );
    }
}

/// The variables of `p` (a sub-pattern of `top`): a name that is not a constant (Lean reads a
/// constructor's name as the constructor).
fn pattern_vars(
    ctx: &ElabContext,
    top: &Located<Pattern>,
    p: &Located<Pattern>,
    out: &mut Vec<(String, oxilean_parse::Span)>,
) {
    match &p.value {
        Pattern::Var(name) => {
            let is_const = ctx.env().get(&Name::str(name)).is_some()
                || ctx.env().find(&Name::str(name)).is_some();
            if !is_const && name != "_" {
                // Planted fault (gate G-b): the variable at the range of its whole pattern.
                let span = if faults::active(TraceFault::TermPatternWholeRange) {
                    top.span.clone()
                } else {
                    p.span.clone()
                };
                out.push((name.clone(), span));
            }
        }
        Pattern::Ctor(_, args) | Pattern::Tuple(args) | Pattern::AnonCtor(args) => {
            for a in args {
                pattern_vars(ctx, top, a, out);
            }
        }
        Pattern::Or(a, b) => {
            pattern_vars(ctx, top, a, out);
            pattern_vars(ctx, top, b, out);
        }
        Pattern::Typed(inner, _) => pattern_vars(ctx, top, inner, out),
        Pattern::Wild | Pattern::Lit(_) => {}
    }
}

/// Notes the name ranges of the binders `expr` writes (a `fun`, a `∀`, a `let`, a `have`, a
/// `suffices`), found among the source's tokens.
fn note_binder_names(rec: &mut crate::info_tree::TermRecording, expr: &Located<SurfaceExpr>) {
    let (names, region_end): (Vec<&String>, usize) = match &expr.value {
        SurfaceExpr::Lam(binders, body) | SurfaceExpr::Pi(binders, body) => {
            (binders.iter().map(|b| &b.name).collect(), body.span.start)
        }
        SurfaceExpr::Let(name, _, val, _) => (vec![name], val.span.start),
        SurfaceExpr::Have(name, ty, _, _) | SurfaceExpr::Suffices(name, ty, _) => {
            (vec![name], ty.span.start)
        }
        _ => return,
    };
    if names.is_empty() {
        return;
    }
    // An address may be a dropped name's again: no range of an earlier node stays.
    for name in &names {
        rec.name_ranges.remove(&(name.as_ptr() as usize));
    }
    // A body the elaborator made up (a `variable` command's probe) has no place of its own.
    let region_end = if region_end > expr.span.start {
        region_end
    } else {
        expr.span.end
    };
    // A signature folded over section variables starts at a variable's type, in an earlier
    // `variable` command: its names are the command's own (after its start); the variables'
    // names are not looked for there (their binders are in their `variable` commands).
    let before_command = rec
        .command_span
        .is_some_and(|(start, _)| expr.span.start < start);
    let mut starts = if before_command {
        Vec::new()
    } else {
        vec![expr.span.start]
    };
    // A declaration's folded signature starts at its first binder's type: its names come
    // before, after the declared name.
    if let Some(from) = rec.names_from {
        if from < expr.span.start || before_command {
            starts.push(from);
        }
    }
    for start in starts {
        // The made-up body of a `variable` command's probe stands at the command's start: the
        // names run to the command's end.
        let end = if region_end > start {
            region_end
        } else {
            rec.command_span.map_or(expr.span.end, |(_, end)| end)
        };
        let found = binder_name_tokens(&rec.tokens, start, end);
        let mut cursor = 0;
        let mut all = true;
        let mut assigned = Vec::new();
        for name in &names {
            match found[cursor.min(found.len())..]
                .iter()
                .position(|(text, _)| text == *name)
            {
                Some(i) => {
                    let (_, span) = &found[cursor + i];
                    cursor += i + 1;
                    assigned.push((name.as_ptr() as usize, span.clone()));
                }
                None => all = false,
            }
        }
        for (key, span) in &assigned {
            let b = rec.positions.span_to_bytes(span);
            rec.name_ranges.insert(*key, (b.start, b.end));
        }
        if all {
            return;
        }
    }
}

/// The identifiers in name position of the binders written between the character offsets
/// `from` and `to`: those outside brackets before a `:`, and those of a bracketed group before
/// its `:` (a group without one, `[Add α]` or `⟨a, b⟩`, names nothing). The scan stops at the
/// end of the binders (`=>`, `,` or `:=` outside brackets).
fn binder_name_tokens(
    tokens: &[oxilean_parse::Token],
    from: usize,
    to: usize,
) -> Vec<(String, oxilean_parse::Span)> {
    let first = tokens.partition_point(|t| t.span.start < from);
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut top_colon = false;
    let mut group: Vec<(String, oxilean_parse::Span)> = Vec::new();
    let mut group_colon = false;
    for t in &tokens[first..] {
        if t.span.start >= to {
            break;
        }
        match &t.kind {
            TokenKind::LParen
            | TokenKind::LBrace
            | TokenKind::LBracket
            | TokenKind::LStrictBrace
            | TokenKind::LAngle => {
                if depth == 0 {
                    group.clear();
                    group_colon = false;
                }
                depth += 1;
            }
            TokenKind::RParen
            | TokenKind::RBrace
            | TokenKind::RBracket
            | TokenKind::RStrictBrace
            | TokenKind::RAngle => {
                depth = depth.saturating_sub(1);
                if depth == 0 && group_colon {
                    out.append(&mut group);
                }
            }
            TokenKind::Colon if depth == 1 => group_colon = true,
            TokenKind::Colon if depth == 0 => top_colon = true,
            TokenKind::FatArrow | TokenKind::Comma | TokenKind::Assign if depth == 0 => break,
            TokenKind::Ident(_) | TokenKind::Underscore => {
                let text = match &t.kind {
                    TokenKind::Ident(text) => text.clone(),
                    _ => "_".to_string(),
                };
                if depth == 0 && !top_colon {
                    out.push((text, t.span.clone()));
                } else if depth == 1 && !group_colon {
                    group.push((text, t.span.clone()));
                }
            }
            _ => {}
        }
    }
    out
}

/// Finishes the nodes `trees` (recorded in `ctx`): solved metavariables substituted, types
/// printed with the readable printer.
fn finish_nodes(ctx: &ElabContext, trees: &mut [InfoTree]) {
    let mut names: HashMap<FVarId, String> = HashMap::new();
    for t in trees.iter() {
        collect_names(t, &mut names);
    }
    let mut printer = TextMemo {
        printer: crate::tactic::trace::pp::Printer::new(ctx.env(), names),
        recent: std::collections::VecDeque::new(),
    };
    let mut lctx_cache: HashMap<usize, SharedLctx> = HashMap::new();
    for t in trees.iter_mut() {
        finish_tree(ctx, &mut printer, &mut lctx_cache, t);
    }
}

/// How many recently printed expressions [`TextMemo`] remembers.
const TEXT_MEMO: usize = 16;

/// The printer with a memory of the last expressions it printed: the types and expected types
/// of neighbouring terms are mostly the same expression (`Nat`, `Prop`, the statement), and a
/// print is a function of the expression (the free-variable names are fixed for a declaration
/// and every print starts from them).
struct TextMemo<'a> {
    printer: crate::tactic::trace::pp::Printer<'a>,
    recent: std::collections::VecDeque<(Expr, String)>,
}

impl TextMemo<'_> {
    fn print(&mut self, e: &Expr) -> String {
        if let Some((_, text)) = self.recent.iter().find(|(x, _)| x == e) {
            return text.clone();
        }
        let text = self.printer.print(e);
        if self.recent.len() == TEXT_MEMO {
            self.recent.pop_back();
        }
        self.recent.push_front((e.clone(), text.clone()));
        text
    }
}

fn collect_names(tree: &InfoTree, names: &mut HashMap<FVarId, String>) {
    let mut add = |lctx: &[LocalContextEntry]| {
        for e in lctx {
            if let Some(f) = e.fvar {
                names.entry(f).or_insert_with(|| e.name.to_string());
            }
        }
    };
    match tree {
        InfoTree::Node { info, children } => {
            match &info.data {
                InfoData::TermInfo(t) => add(&t.lctx),
                InfoData::NotElaborated(n) => add(&n.lctx),
                InfoData::BinderInfo(b) => add(&b.lctx),
                _ => {}
            }
            for c in children {
                collect_names(c, names);
            }
        }
        InfoTree::Context { lctx, children, .. } => {
            add(lctx);
            for c in children {
                collect_names(c, names);
            }
        }
        InfoTree::Hole { .. } => {}
    }
}

fn finish_lctx(
    ctx: &ElabContext,
    cache: &mut HashMap<usize, SharedLctx>,
    lctx: &SharedLctx,
) -> SharedLctx {
    let key = Rc::as_ptr(lctx) as *const LocalContextEntry as usize;
    cache
        .entry(key)
        .or_insert_with(|| {
            lctx.iter()
                .map(|e| {
                    let mut e = e.clone();
                    e.ty = super::binders::instantiate_solved_metas(ctx, &e.ty);
                    e
                })
                .collect::<Vec<_>>()
                .into()
        })
        .clone()
}

fn finish_tree(
    ctx: &ElabContext,
    printer: &mut TextMemo<'_>,
    cache: &mut HashMap<usize, SharedLctx>,
    tree: &mut InfoTree,
) {
    let inst = |e: &Expr| super::binders::instantiate_solved_metas(ctx, e);
    match tree {
        InfoTree::Node { info, children } => {
            match &mut info.data {
                InfoData::TermInfo(t) => {
                    t.expr = inst(&t.expr);
                    t.ty = t.ty.as_ref().map(inst);
                    t.expected = t.expected.as_ref().map(inst);
                    t.lctx = finish_lctx(ctx, cache, &t.lctx);
                    t.text = Some(TermText {
                        expr: Some(printer.print(&t.expr)),
                        ty: t.ty.as_ref().map(|ty| printer.print(ty)),
                        expected: t.expected.as_ref().map(|ty| printer.print(ty)),
                    });
                }
                InfoData::NotElaborated(n) => {
                    n.lctx = finish_lctx(ctx, cache, &n.lctx);
                }
                InfoData::BinderInfo(b) => {
                    b.ty = b.ty.as_ref().map(inst);
                    b.lctx = finish_lctx(ctx, cache, &b.lctx);
                    if let Some(ty) = &b.ty {
                        b.ty_text = Some(printer.print(ty));
                        let locals: Vec<FVarId> = b.lctx.iter().filter_map(|e| e.fvar).collect();
                        b.printers_agree =
                            crate::tactic::trace::render::printers_agree(ty, &locals);
                    }
                }
                InfoData::RefInfo(r) => {
                    r.ty = r.ty.as_ref().map(inst);
                    r.ty_text = r.ty.as_ref().map(|ty| printer.print(ty));
                }
                _ => {}
            }
            for c in children {
                finish_tree(ctx, printer, cache, c);
            }
        }
        InfoTree::Context { lctx, children, .. } => {
            for e in lctx.iter_mut() {
                e.ty = inst(&e.ty);
            }
            for c in children {
                finish_tree(ctx, printer, cache, c);
            }
        }
        InfoTree::Hole { .. } => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(src: &str, from: usize, to: usize) -> Vec<String> {
        let tokens = oxilean_parse::Lexer::new(src).tokenize();
        binder_name_tokens(&tokens, from, to)
            .into_iter()
            .map(|(n, _)| n)
            .collect()
    }

    #[test]
    fn names_of_fun_and_groups() {
        let src = "fun x (y z : Nat) [Add Nat] {w : Nat} => x";
        assert_eq!(names(src, 0, src.len()), vec!["x", "y", "z", "w"]);
    }

    #[test]
    fn names_stop_at_colon_and_comma() {
        let src = "∀ n : Nat, P n";
        assert_eq!(names(src, 0, src.len()), vec!["n"]);
        let src = "let v : T := w";
        assert_eq!(names(src, 0, src.len()), vec!["v"]);
    }

    #[test]
    fn anonymous_constructor_pattern_names_nothing() {
        let src = "fun ⟨a, b⟩ => a";
        assert!(names(src, 0, src.len()).is_empty());
    }
}
