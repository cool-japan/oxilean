//! The frontend's part of the term information ([`crate::info_tree::terms`],
//! [`FrontendOptions::term_info`](super::FrontendOptions::term_info)): per command, where the
//! binder names of its signature start, the binder of its declared name, the constants declared
//! so far, and the terms of its tactic blocks moved under the tactic steps that elaborated them.

use std::collections::{HashMap, HashSet};

use oxilean_kernel::{FVarId, Name};
use oxilean_parse::{PositionMap, TokenKind};

use super::types::DeclElab;
use crate::info_tree::{
    BinderData, BinderKind, BinderOrigin, InfoData, InfoTree, InfoTreeBuilder, RefTarget,
};
use crate::tactic::trace::{DeclTrace, StepKind};

/// Prepares the recording for the command `decl` (its node is the builder's current one).
pub(super) fn begin_command(
    builder: &mut InfoTreeBuilder,
    decl: &DeclElab,
    positions: &PositionMap,
) {
    if let Some(rec) = builder.terms_mut() {
        rec.names_from = Some(match decl.name_bytes {
            Some(b) => positions.byte_to_char(b.end),
            None => decl.span.start,
        });
        rec.command_span = Some((decl.span.start, decl.span.end));
        // Free variables start again in every declaration's context.
        rec.name_ranges.clear();
        rec.binder_of.clear();
        rec.binder_hist.clear();
        rec.display.clear();
        rec.section_context.clear();
        rec.section_active = false;
        rec.section_fvars.clear();
        rec.last_lctx = None;
    }
}

/// Finishes the command `decl` (elaborated; its node is still the builder's current one): the
/// binder of its declared name, the constant registered for the references after it, and the
/// terms of its `by` blocks moved under their tactic steps.
pub(super) fn end_command(
    builder: &mut InfoTreeBuilder,
    decl: &DeclElab,
    positions: &PositionMap,
    env: &oxilean_kernel::Environment,
    first_error: Option<&crate::verdict::Blame>,
) {
    let tactic = match &decl.trace {
        Some(trace) => tactic_binders(builder, trace, positions),
        None => Vec::new(),
    };
    // A reference to a local is defined by the first binder of its free variable (`intro _`,
    // before a `rename_i hp` names it), as Lean's records have it.
    let mut by_fvar: HashMap<FVarId, (usize, usize)> = HashMap::new();
    for b in &tactic {
        by_fvar.entry(b.fvar).or_insert(b.range);
    }
    for b in tactic.into_iter().filter(|b| !b.alias) {
        builder.add_info_leaf(
            b.range.0,
            b.range.1,
            InfoData::BinderInfo(Box::new(BinderData {
                name: Name::str(&b.name),
                fvar: Some(b.fvar),
                ty: b.ty,
                kind: BinderKind::Explicit,
                origin: BinderOrigin::Tactic,
                pattern: b.pattern,
                lctx: Vec::new().into(),
                ty_text: None,
                printers_agree: false,
            })),
        );
    }
    if matches!(decl.surface, oxilean_parse::Decl::Variable { .. }) {
        let mut vars = Vec::new();
        for t in builder.children_from_mut(0) {
            collect_local_binders(t, &mut vars);
        }
        if let Some(rec) = builder.terms_mut() {
            rec.section_vars.extend(vars);
        }
    }
    let hist = builder
        .terms()
        .map(|r| r.binder_hist.clone())
        .unwrap_or_default();
    for t in builder.children_from_mut(0) {
        fill_local_defs(t, &by_fvar, &hist);
    }
    if let Some(trace) = &decl.trace {
        let aliases = substitution_aliases(trace, &by_fvar, &hist);
        if !aliases.is_empty() {
            for t in builder.children_from_mut(0) {
                apply_aliases(t, &aliases);
            }
        }
    }
    // An anonymous instance is declared under a generated name at its `instance` keyword.
    let name = decl
        .kernel_name
        .clone()
        .or_else(|| decl.name.as_deref().map(Name::str))
        .or_else(|| {
            matches!(decl.surface, oxilean_parse::Decl::InstanceDecl { .. })
                .then(|| Name::str("instance"))
        });
    // A declaration that failed by the user's error and was not added (a theorem whose
    // statement failed) declares nothing: Lean records no binder for its name.
    // Lean records the binder of a declaration's name once the declaration is added
    // (`elabMutualDef`, after `addPreDefinitions`): an exception before that records none. Two
    // such exceptions OxiLean can tell (S2-06 of round 3): a definition written without a type
    // whose value did not elaborate ("Failed to infer type of definition"), and a theorem whose
    // statement is certainly no proposition ("type of theorem is not a proposition").
    let aborted = decl.left_out
        || match &decl.surface {
            // Without a written type, the type is the value's: Lean adds no declaration when the
            // value fails ("failed to infer binder type", "expected type must be known"). OxiLean
            // has no type when the value did not elaborate (its type is a `sorry`), and records no
            // binder: whether Lean adds it is not known. One exception: a value that stopped only at
            // a declaration of this file OxiLean did not elaborate (`abbrev Grid := List (List
            // Color)`) is OxiLean's own gap, and the binder is recorded as for an elaborated value.
            // A constant of Lean's library is no such case: `Int.add_neg_cancel` stops at `Int`,
            // and Lean has no `Int.add_neg_cancel` (it adds nothing).
            oxilean_parse::Decl::Definition { ty: None, .. }
                if decl.status != super::DeclStatus::Checked
                    && decl.ty.as_ref().is_none_or(is_sorry_type)
                    && !first_error.is_some_and(is_cascade) =>
            {
                true
            }
            oxilean_parse::Decl::Definition { val, .. } => {
                compiler_rejects(val, positions.text(), decl)
            }
            oxilean_parse::Decl::Theorem { .. } => decl
                .ty
                .as_ref()
                .is_some_and(|t| certainly_not_a_proposition(env, t)),
            _ => false,
        };
    let declared =
        !aborted && (decl.kernel_name.is_some() || decl.status != super::DeclStatus::ElabError);
    if let (Some(name), Some(range), true) = (name, decl.name_bytes, declared) {
        let range = (range.start, range.end);
        if decl.kernel_name.is_some() {
            if let Some(rec) = builder.terms_mut() {
                rec.consts.insert(name.to_string(), range);
            }
        }
        let children = builder.take_children_from(0);
        builder.add_info_leaf(
            range.0,
            range.1,
            InfoData::BinderInfo(Box::new(BinderData {
                name,
                fvar: None,
                ty: decl.ty.clone(),
                kind: BinderKind::Explicit,
                origin: BinderOrigin::Declaration,
                pattern: false,
                lctx: Vec::new().into(),
                ty_text: None,
                printers_agree: false,
            })),
        );
        for c in children {
            builder.add_tree(c);
        }
    }
    let children = builder.take_children_from(0);
    for c in attach_terms_to_steps(children) {
        builder.add_tree(c);
    }
}

/// The tactics whose new hypotheses are bound by names written in them (Lean's binders of
/// `intro`, of the alternatives of `cases` and `induction`, of `rcases` patterns, …). A tactic
/// that replaces a hypothesis (`specialize`, `rw … at h`) binds nothing.
const BINDING_TACTICS: &[&str] = &[
    "intro",
    "intros",
    "rintro",
    "cases",
    "rcases",
    "obtain",
    "induction",
    "have",
    "next",
    "case",
    "rename_i",
    "let",
    "set",
    "match",
    "show",
    "suffices",
    "fun",
];

/// A binder a tactic step wrote.
struct TacticBinder {
    name: String,
    range: (usize, usize),
    fvar: FVarId,
    ty: Option<oxilean_kernel::Expr>,
    /// A pattern variable: a name in the `⟨…⟩` pattern of `have ⟨hp, _⟩ := h` (Lean's
    /// `letPatDecl`, elaborated as a `match`).
    pattern: bool,
    /// Another free variable for a name the step bound already (`rcases h with ⟨_, hq⟩, hr |
    /// hs⟩`: each alternative's goal has its own `hq`); only the references use it.
    alias: bool,
}

/// The tactics whose `⟨…⟩` patterns Lean elaborates as the patterns of a `match`
/// (`intro ⟨_, hq⟩`, `have ⟨hp, _⟩ := h`): a `_` there is a hole, it binds nothing. (An
/// `rcases` / `obtain` / `rintro` pattern names every component, `_` included.)
const MATCH_PATTERN_TACTICS: &[&str] = &["intro", "intros", "have", "let"];

/// For each token of `tokens[from..]` up to `end`: whether it lies inside an anonymous
/// constructor `⟨…⟩` written before the step's first `:=` (the pattern of `have ⟨…⟩ := e`).
/// Whether the failure `blame` stands only on a declaration of this file OxiLean did not
/// elaborate.
fn is_cascade(blame: &crate::verdict::Blame) -> bool {
    matches!(blame, crate::verdict::Blame::Limit(l)
        if l.kind == crate::verdict::LimitKind::FileGap)
}

/// Whether `ty` is a placeholder `sorryAx …` (the type of a value that did not elaborate).
fn is_sorry_type(ty: &oxilean_kernel::Expr) -> bool {
    let mut head = ty;
    while let oxilean_kernel::Expr::App(f, _) = head {
        head = f;
    }
    matches!(head, oxilean_kernel::Expr::Const(n, _) if n.to_string() == "sorryAx")
}

/// Whether Lean's compiler rejects the definition with value `val` (and so never adds it): a
/// definition not written `noncomputable` whose value uses `Classical.choice`, the one axiom of
/// the prelude that computes a value ("`Classical.choice` not supported by code generator;
/// consider marking definition as `noncomputable`").
fn compiler_rejects(
    val: &oxilean_parse::Located<oxilean_parse::SurfaceExpr>,
    text: &str,
    decl: &DeclElab,
) -> bool {
    // The parser reads a dotted name as a projection chain (`Classical.choice` is
    // `Proj(Var("Classical"), "choice")`).
    fn spelled(e: &oxilean_parse::SurfaceExpr) -> Option<String> {
        match e {
            oxilean_parse::SurfaceExpr::Var(n) => Some(n.clone()),
            oxilean_parse::SurfaceExpr::Proj(inner, field) => {
                spelled(&inner.value).map(|p| format!("{p}.{field}"))
            }
            _ => None,
        }
    }
    fn uses_choice(e: &oxilean_parse::Located<oxilean_parse::SurfaceExpr>) -> bool {
        spelled(&e.value).is_some_and(|n| n.trim_start_matches("_root_.") == "Classical.choice")
            || e.value.children().into_iter().any(uses_choice)
    }
    let head = decl
        .name_bytes
        .and_then(|n| text.get(decl.bytes.start..n.start))
        .unwrap_or_default();
    !head.split_whitespace().any(|w| w == "noncomputable") && uses_choice(val)
}

/// Whether the statement `ty` (its binders stripped) is certainly typed in a universe above
/// `Prop`: its conclusion, closed, has the type `Sort (u+1)`.
fn certainly_not_a_proposition(
    env: &oxilean_kernel::Environment,
    ty: &oxilean_kernel::Expr,
) -> bool {
    use oxilean_kernel::Expr;
    let mut body = ty;
    while let Expr::Pi(_, _, _, b) = body {
        body = b;
    }
    if oxilean_kernel::instantiate::has_loose_bvars(body) {
        return false;
    }
    let mut tc = oxilean_kernel::TypeChecker::new(env);
    match tc.infer_type(body) {
        Ok(sort) => matches!(tc.whnf(&sort), Expr::Sort(l) if l.is_succ()),
        Err(_) => false,
    }
}

fn inside_pattern_ctor(tokens: &[oxilean_parse::Token], from: usize, end: usize) -> Vec<bool> {
    let mut depth = 0usize;
    let mut out = Vec::new();
    let mut after_assign = false;
    for t in tokens[from.min(tokens.len())..]
        .iter()
        .take_while(|t| t.span.start < end)
    {
        match t.kind {
            TokenKind::Assign if depth == 0 => after_assign = true,
            TokenKind::LAngle if !after_assign => depth += 1,
            TokenKind::RAngle if depth > 0 => depth -= 1,
            _ => {}
        }
        out.push(depth > 0 && !after_assign && !matches!(t.kind, TokenKind::LAngle));
    }
    out
}

/// The binders the tactic steps of `trace` wrote: a hypothesis a binding step brings (in its
/// goals after, or in the goals its inner steps start from) at the first token of the step that
/// spells its name (`_` for an inaccessible one), in order.
fn tactic_binders(
    builder: &InfoTreeBuilder,
    trace: &DeclTrace,
    positions: &PositionMap,
) -> Vec<TacticBinder> {
    let Some(rec) = builder.terms() else {
        return Vec::new();
    };
    let tokens = rec.tokens.clone();
    // A free variable is bound once per name: `intro _` binds `a✝`, a later `rename_i hp`
    // binds `hp` for the same variable.
    let mut claimed: HashSet<(FVarId, String)> = HashSet::new();
    let mut used_tokens: HashSet<usize> = HashSet::new();
    let mut out = Vec::new();
    for step in &trace.steps {
        if matches!(step.kind, StepKind::Block | StepKind::ByToken) {
            continue;
        }
        if !BINDING_TACTICS.contains(&step.name.as_str()) {
            continue;
        }
        // A hypothesis the step brings: a new free variable, or one it renamed (`next hp =>`
        // and `case inl hp =>` name the inaccessible `h✝` of a case: Lean's
        // `renameInaccessibles` keeps the free variable and records the written name as its
        // binder).
        let before: HashMap<FVarId, &str> = step
            .goals_before
            .iter()
            .flat_map(|g| {
                g.hyp_fvars
                    .iter()
                    .zip(g.hyp_names.iter())
                    .filter_map(|(f, n)| f.map(|f| (f, n.as_str())))
            })
            .collect();
        let inner = descendants(trace, step.id)
            .into_iter()
            .flat_map(|s| s.goals_before.iter());
        // Per goal, its new hypotheses in order, each at the next token of the step spelling
        // its name that no binder claimed yet (`| cons x xs ih`: `xs` after `x`, not the target
        // of `induction xs`). The goals of the inner steps come in their order, not in the
        // written one (`have h1 := by have h2 := by have h3 …` meets `h3` before `h2`), so the
        // search starts again at the step for each goal.
        let first = tokens.partition_point(|t| t.span.start < step.span.start);
        let match_patterns = MATCH_PATTERN_TACTICS.contains(&step.name.as_str());
        let in_ctor = inside_pattern_ctor(&tokens, first, step.span.end);
        // The tokens this step bound, by index: the binder's name.
        let mut step_tokens: HashMap<usize, String> = HashMap::new();
        let in_ctor_at =
            |k: usize| match_patterns && in_ctor.get(k - first).copied().unwrap_or(false);
        for g in step.goals_after.iter().chain(inner) {
            let mut cursor = first;
            for (i, fvar) in g.hyp_fvars.iter().enumerate() {
                let Some(fvar) = *fvar else {
                    continue;
                };
                let Some(name) = g.hyp_names.get(i) else {
                    continue;
                };
                if before.get(&fvar).is_some_and(|b| *b == name.as_str())
                    || claimed.contains(&(fvar, name.clone()))
                {
                    continue;
                }
                // `a✝`, also numbered as the infoview shows it when several share the name
                // (`a✝¹`).
                let inaccessible = name.contains('\u{271d}');
                let found = tokens[cursor.min(tokens.len())..]
                    .iter()
                    .enumerate()
                    .take_while(|(_, t)| t.span.start < step.span.end)
                    .find(|(k, t)| {
                        !used_tokens.contains(&(cursor + k))
                            && match &t.kind {
                                TokenKind::Ident(text) => text == name,
                                TokenKind::Underscore => inaccessible && !in_ctor_at(cursor + k),
                                _ => false,
                            }
                    })
                    .map(|(k, _)| cursor + k);
                let found_alias = found.is_none().then(|| {
                    let mut ks: Vec<usize> = step_tokens
                        .iter()
                        .filter(|(k, n)| **k >= cursor && *n == name)
                        .map(|(k, _)| *k)
                        .collect();
                    ks.sort_unstable();
                    ks.first().copied()
                });
                if let Some(Some(k)) = found_alias {
                    cursor = k + 1;
                    claimed.insert((fvar, name.clone()));
                    let b = positions.span_to_bytes(&tokens[k].span);
                    out.push(TacticBinder {
                        name: name.clone(),
                        range: (b.start, b.end),
                        fvar,
                        ty: None,
                        pattern: false,
                        alias: true,
                    });
                    continue;
                }
                if let Some(k) = found {
                    let t = &tokens[k];
                    used_tokens.insert(k);
                    step_tokens.insert(k, name.clone());
                    cursor = k + 1;
                    claimed.insert((fvar, name.clone()));
                    let b = positions.span_to_bytes(&t.span);
                    // The binder is named as Lean names the local (`a✝`): the number is the
                    // infoview's, added when it shows several locals of one name.
                    let binder_name = match name.find('\u{271d}') {
                        Some(i) => name[..i + '\u{271d}'.len_utf8()].to_string(),
                        None => name.clone(),
                    };
                    out.push(TacticBinder {
                        name: binder_name,
                        range: (b.start, b.end),
                        fvar,
                        ty: g.hyp_types.get(i).cloned(),
                        pattern: in_ctor_at(k) && step.name != "intro" && step.name != "intros",
                        alias: false,
                    });
                }
            }
        }
    }
    out
}

/// The local binders in `tree` (name, range).
fn collect_local_binders(tree: &InfoTree, out: &mut Vec<(String, (usize, usize))>) {
    match tree {
        InfoTree::Node { info, children } => {
            if let InfoData::BinderInfo(b) = &info.data {
                if b.origin != BinderOrigin::Declaration {
                    out.push((b.name.to_string(), info.stx_range));
                }
            }
            for c in children {
                collect_local_binders(c, out);
            }
        }
        InfoTree::Context { children, .. } => {
            for c in children {
                collect_local_binders(c, out);
            }
        }
        InfoTree::Hole { .. } => {}
    }
}

/// The steps under step `id`, in order.
fn descendants(trace: &DeclTrace, id: usize) -> Vec<&crate::tactic::trace::TraceStep> {
    let mut ids = vec![id];
    let mut out = Vec::new();
    for s in &trace.steps {
        if s.parent.is_some_and(|p| ids.contains(&p)) {
            ids.push(s.id);
            out.push(s);
        }
    }
    out
}

/// Sets the definition of every reference to a local recorded without one: a tactic's binder
/// (`tactic`), or a binder of the declaration's term (`hist`; a `by` block elaborated after the
/// term refers to the term's locals when its scopes are closed).
fn fill_local_defs(
    tree: &mut InfoTree,
    tactic: &HashMap<FVarId, (usize, usize)>,
    hist: &HashMap<FVarId, (usize, usize)>,
) {
    match tree {
        InfoTree::Node { info, children } => {
            if let InfoData::RefInfo(r) = &mut info.data {
                if let RefTarget::Local { fvar, def } = &mut r.target {
                    if def.is_none() {
                        *def = tactic.get(fvar).or_else(|| hist.get(fvar)).copied();
                    }
                }
            }
            for c in children {
                fill_local_defs(c, tactic, hist);
            }
        }
        InfoTree::Context { children, .. } => {
            for c in children {
                fill_local_defs(c, tactic, hist);
            }
        }
        InfoTree::Hole { .. } => {}
    }
}

/// The locals a step substituted away (`cases h` / `subst h` with `h : a = b` replaces `b` by
/// `a`), as binder ranges: eliminated → kept. Lean records the substitution as an alias of the
/// free variables (`FVarAliasInfo`), and the server's references follow it: every reference to
/// `b` in the declaration is defined at `a`'s binder.
fn substitution_aliases(
    trace: &DeclTrace,
    tactic: &HashMap<FVarId, (usize, usize)>,
    hist: &HashMap<FVarId, (usize, usize)>,
) -> HashMap<(usize, usize), (usize, usize)> {
    const SUBSTITUTING: &[&str] = &["cases", "subst", "rcases", "obtain", "induction"];
    let range_of = |f: &FVarId| tactic.get(f).or_else(|| hist.get(f)).copied();
    let mut out = HashMap::new();
    for step in &trace.steps {
        if !SUBSTITUTING.contains(&step.name.as_str()) || step.kind != StepKind::Tactic {
            continue;
        }
        let after: HashSet<FVarId> = step
            .goals_after
            .iter()
            .flat_map(|g| g.hyp_fvars.iter().flatten().copied())
            .collect();
        if step.goals_after.is_empty() {
            continue;
        }
        for g in &step.goals_before {
            for (i, ty) in g.hyp_types.iter().enumerate() {
                let Some(Some(h)) = g.hyp_fvars.get(i) else {
                    continue;
                };
                if after.contains(h) {
                    continue;
                }
                let Some((x, y)) = eq_of_locals(ty) else {
                    continue;
                };
                let (gone, kept) = match (after.contains(&x), after.contains(&y)) {
                    (true, false) => (y, x),
                    (false, true) => (x, y),
                    _ => continue,
                };
                if let (Some(from), Some(to)) = (range_of(&gone), range_of(&kept)) {
                    out.insert(from, to);
                }
            }
        }
    }
    out
}

/// `x` and `y` when `ty` is `@Eq _ x y` with both sides free variables.
fn eq_of_locals(ty: &oxilean_kernel::Expr) -> Option<(FVarId, FVarId)> {
    use oxilean_kernel::Expr;
    let Expr::App(f, rhs) = ty else {
        return None;
    };
    let Expr::App(f, lhs) = f.as_ref() else {
        return None;
    };
    let Expr::App(head, _) = f.as_ref() else {
        return None;
    };
    match (head.as_ref(), lhs.as_ref(), rhs.as_ref()) {
        (Expr::Const(n, _), Expr::FVar(x), Expr::FVar(y)) if n.to_string() == "Eq" => {
            Some((*x, *y))
        }
        _ => None,
    }
}

/// Redirects the references defined at an eliminated local's binder to the kept one's.
fn apply_aliases(tree: &mut InfoTree, aliases: &HashMap<(usize, usize), (usize, usize)>) {
    match tree {
        InfoTree::Node { info, children } => {
            if let InfoData::RefInfo(r) = &mut info.data {
                if let RefTarget::Local { def: Some(d), .. } = &mut r.target {
                    if let Some(to) = aliases.get(d) {
                        *d = *to;
                    }
                }
            }
            for c in children {
                apply_aliases(c, aliases);
            }
        }
        InfoTree::Context { children, .. } => {
            for c in children {
                apply_aliases(c, aliases);
            }
        }
        InfoTree::Hole { .. } => {}
    }
}

/// `trees` (a command's children) with the children of every `by` term node moved under the
/// innermost tactic step whose range holds them: a tactic's term arguments are elaborated while
/// the tactic runs, inside the `by` term.
pub(super) fn attach_terms_to_steps(mut trees: Vec<InfoTree>) -> Vec<InfoTree> {
    let mut moved = Vec::new();
    for t in &mut trees {
        if !is_tactic(t) {
            take_by_children(t, &mut moved);
        }
    }
    // A tree outside every `by` node that lies in a step (the terms of a `by` block elaborated
    // after its term, a tactic's binder) goes under the step too.
    let steps: Vec<(usize, usize)> = trees
        .iter()
        .filter(|t| is_tactic(t))
        .filter_map(InfoTree::range)
        .collect();
    let (inside, rest): (Vec<InfoTree>, Vec<InfoTree>) = trees.into_iter().partition(|t| {
        !is_tactic(t)
            && !is_by(t)
            && t.range()
                .is_some_and(|r| steps.iter().any(|s| s.0 <= r.0 && r.1 <= s.1))
    });
    let mut trees = rest;
    moved.extend(inside);
    let mut kept = Vec::new();
    for c in moved {
        let Some(range) = c.range() else {
            kept.push(c);
            continue;
        };
        let mut slot = None;
        for t in trees.iter_mut().filter(|t| is_tactic(t)) {
            if let Some(node) = innermost_step(t, range) {
                slot = Some(node);
                break;
            }
        }
        match slot {
            Some(InfoTree::Node { children, .. }) => children.push(c),
            _ => kept.push(c),
        }
    }
    trees.extend(kept);
    trees
}

fn is_by(t: &InfoTree) -> bool {
    match t {
        InfoTree::Node { info, .. } => match &info.data {
            InfoData::TermInfo(d) => d.form == "by",
            InfoData::NotElaborated(d) => d.form == "by",
            _ => false,
        },
        _ => false,
    }
}

fn is_tactic(t: &InfoTree) -> bool {
    matches!(t, InfoTree::Node { info, .. } if matches!(info.data, InfoData::TacticInfo { .. }))
}

/// Takes the children of the `by` term nodes in `t` (not looking inside a `by` node: a nested
/// block is a term of a step of the outer one, moved with it).
fn take_by_children(t: &mut InfoTree, out: &mut Vec<InfoTree>) {
    match t {
        InfoTree::Node { info, children } => {
            let is_by = match &info.data {
                InfoData::TermInfo(d) => d.form == "by",
                InfoData::NotElaborated(d) => d.form == "by",
                _ => false,
            };
            if is_by {
                out.append(children);
            } else {
                for c in children {
                    take_by_children(c, out);
                }
            }
        }
        InfoTree::Context { children, .. } => {
            for c in children {
                take_by_children(c, out);
            }
        }
        InfoTree::Hole { .. } => {}
    }
}

/// The innermost tactic node of `t` whose range holds `range`.
fn innermost_step(t: &mut InfoTree, range: (usize, usize)) -> Option<&mut InfoTree> {
    let holds = match &*t {
        InfoTree::Node { info, .. } => {
            matches!(info.data, InfoData::TacticInfo { .. })
                && info.stx_range.0 <= range.0
                && range.1 <= info.stx_range.1
        }
        _ => false,
    };
    if !holds {
        return None;
    }
    let inner = match &*t {
        InfoTree::Node { children, .. } => children.iter().position(|c| {
            matches!(c, InfoTree::Node { info, .. }
                if matches!(info.data, InfoData::TacticInfo { .. })
                    && info.stx_range.0 <= range.0
                    && range.1 <= info.stx_range.1)
        }),
        _ => None,
    };
    match (inner, t) {
        (Some(i), InfoTree::Node { children, .. }) => innermost_step(&mut children[i], range),
        (None, t) => Some(t),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::{elaborate_source, environment, EnvSetup, FrontendOptions};

    /// The declarations Lean never adds record no binder of their name (S2-06 of round 3):
    /// a computable `def` using `Classical.choice`, a definition without a type whose value
    /// failed, a theorem whose statement is no proposition; the others do.
    #[test]
    fn binders_of_declarations_lean_does_not_add() {
        let src = "def pick : Nat := Classical.choice True\n\
                   noncomputable def pick2 : Nat := Classical.choice True\n\
                   def c7 := fun x => x\n\
                   theorem t (h : True) : Nat := 0\n\
                   def ok : Nat := 0\n";
        let (mut env, _) = environment(EnvSetup::Prelude);
        let mut opts = FrontendOptions::default();
        opts.term_info = true;
        let file = elaborate_source(src, &mut env, &opts);
        fn walk(t: &crate::info_tree::InfoTree, out: &mut Vec<String>) {
            if let crate::info_tree::InfoTree::Node { info, children } = t {
                if let crate::info_tree::InfoData::BinderInfo(b) = &info.data {
                    if b.origin == crate::info_tree::BinderOrigin::Declaration {
                        out.push(b.name.to_string());
                    }
                }
                for c in children {
                    walk(c, out);
                }
            }
        }
        let mut declared = Vec::new();
        for t in &file.info_trees {
            walk(t, &mut declared);
        }
        assert_eq!(
            declared,
            vec!["pick2".to_string(), "ok".to_string()],
            "{declared:?}"
        );
    }

    /// An argument after the function's explicit binders, where the type is a metavariable
    /// applied (`Eq.subst p h hp`: `?motive b`), is not elaborated: Lean solves the postponed
    /// problems first and records no reference to it (S2-06 of round 3).
    #[test]
    fn no_reference_to_an_argument_lean_does_not_elaborate() {
        let src = "theorem s (a b : Nat) (h : a = b) (p : Nat → Prop) (hp : p a) : p b := \
                   Eq.subst p h hp\n";
        let (mut env, _) = environment(EnvSetup::Prelude);
        let mut opts = FrontendOptions::default();
        opts.term_info = true;
        let file = elaborate_source(src, &mut env, &opts);
        fn walk(t: &crate::info_tree::InfoTree, out: &mut Vec<(String, usize)>) {
            if let crate::info_tree::InfoTree::Node { info, children } = t {
                if let crate::info_tree::InfoData::RefInfo(r) = &info.data {
                    out.push((r.name.to_string(), info.stx_range.0));
                }
                for c in children {
                    walk(c, out);
                }
            }
        }
        let mut refs = Vec::new();
        for t in &file.info_trees {
            walk(t, &mut refs);
        }
        let value_at = src.find("Eq.subst").unwrap_or(0);
        let in_value: Vec<&str> = refs
            .iter()
            .filter(|(_, at)| *at >= value_at)
            .map(|(n, _)| n.as_str())
            .collect();
        assert!(!in_value.contains(&"hp"), "{refs:?}");
        // The outcome is OxiLean's limit, never an error charged to the user (the term gate
        // compares the references with Lean's on the fixture `r3i_prelude_soundness`).
        assert!(
            file.diagnostics
                .iter()
                .any(|d| d.blame.is_limit() && d.message.contains("not known yet")),
            "{:?}",
            file.diagnostics
                .iter()
                .map(|d| &d.message)
                .collect::<Vec<_>>()
        );
        assert!(!file.diagnostics.iter().any(|d| d.blame.is_user()));
    }
}
