//! Building the data-flow DAG of one term from its surface tree and its term records (the rules
//! are in the module documentation of [`crate::flow`]).

use super::records::{binder_type, Bytes, Records};
use crate::convert;
use crate::dag::faults::{self, AnalysisFault};
use crate::protocol::{
    BinderRole, DataFlowDag, Diagnostic, FlowBinder, FlowEdge, FlowEdgeKind, FlowNode,
    FlowNodeKind, FlowOutcome, FlowScope, VisibleBinding,
};
use oxilean_elab::infer::contains_mvar_approx;
use oxilean_elab::info_tree::{BinderOrigin, Info, InfoData};
use oxilean_parse::{Located, PositionMap, SurfaceExpr};
use std::collections::{BTreeMap, HashMap};

/// A built graph with the byte range of every node (for the current node, without a search
/// through positions).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuiltDag {
    /// The graph.
    pub dag: DataFlowDag,
    /// `bytes[i]` is the byte range of node `i`.
    pub bytes: Vec<Bytes>,
}

impl BuiltDag {
    /// The innermost node whose range holds byte `byte` (an empty range holds its start; of two
    /// nodes with the same range, the later one, which is the part).
    pub fn node_at(&self, byte: usize) -> Option<usize> {
        let holding = self
            .bytes
            .iter()
            .enumerate()
            .filter(|(_, &(s, e))| s <= byte && byte < e.max(s + 1));
        if faults::active(AnalysisFault::OutermostFlowNode) {
            return holding.max_by_key(|(_, &(s, e))| e - s).map(|(i, _)| i);
        }
        holding
            .min_by_key(|(i, &(s, e))| (e - s, usize::MAX - i))
            .map(|(i, _)| i)
    }
}

/// The role of a value in its construct: decides its node kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    Result,
    Other,
    Condition,
    ConditionPart,
    Scrutinee,
}

impl Role {
    fn kind(self) -> FlowNodeKind {
        match self {
            Role::Result => FlowNodeKind::Result,
            Role::Other => FlowNodeKind::Other,
            Role::Condition => FlowNodeKind::Condition,
            Role::ConditionPart => FlowNodeKind::ConditionPart,
            Role::Scrutinee => FlowNodeKind::MatchScrutinee,
        }
    }
    /// The role of a part that carries its construct's value onward (the body of a `fun` or a
    /// `let`, a branch).
    fn onward(self) -> Role {
        if self == Role::Result {
            Role::Result
        } else {
            Role::Other
        }
    }
}

/// What the builder knows of a node before the graph is finished.
struct Draft {
    kind: FlowNodeKind,
    bytes: Bytes,
    binder: Option<(String, Bytes, Option<String>, BinderRole)>,
    parent: Option<usize>,
    children: Vec<usize>,
    bindings: Vec<VisibleBinding>,
    expr: Option<String>,
    ty: Option<String>,
    expected: Option<String>,
    outcome: FlowOutcome,
    /// No unsolved metavariable in the node's own term or type.
    solved: bool,
}

/// The facts of a term record.
struct Facts {
    outcome: FlowOutcome,
    expr: Option<String>,
    ty: Option<String>,
    expected: Option<String>,
    bindings: Vec<VisibleBinding>,
    solved: bool,
}

/// Whether a surface node is a construct with a node of its own (rather than a value whose
/// nested constructs are its parts).
fn is_construct(e: &SurfaceExpr) -> bool {
    matches!(
        e,
        SurfaceExpr::Lam(..)
            | SurfaceExpr::LamAlts(_)
            | SurfaceExpr::Let(..)
            | SurfaceExpr::LetPattern(_)
            | SurfaceExpr::Have(..)
            | SurfaceExpr::Suffices(..)
            | SurfaceExpr::If(..)
            | SurfaceExpr::Match(..)
            | SurfaceExpr::MultiMatch(_)
            | SurfaceExpr::ByTactic(_)
            | SurfaceExpr::Do(_)
    )
}

/// The term record of a surface node at `bytes` (the parser's range, trimmed): the record at
/// that range, up to parentheses and whitespace (`Records::term`). There is no other fallback:
/// a node whose range the recorder did not record has no record (see `gg_structure`).
pub fn record_of<'a>(records: &Records<'a>, text: &str, bytes: Bytes) -> Option<&'a Info> {
    records.term(text, bytes)
}

/// The parts of a value through which values flow, labelled: the head and arguments of an
/// application, the components of a tuple, … (types are left out: they are not data flow).
fn value_parts(e: &SurfaceExpr) -> Vec<(String, &Located<SurfaceExpr>)> {
    fn numbered<'e>(
        prefix: &str,
        es: &'e [Located<SurfaceExpr>],
    ) -> Vec<(String, &'e Located<SurfaceExpr>)> {
        es.iter()
            .enumerate()
            .map(|(i, x)| (format!("{prefix} {}", i + 1), x))
            .collect()
    }
    match e {
        SurfaceExpr::App(..) => {
            let mut args = Vec::new();
            let mut head = e;
            let mut head_loc = None;
            while let SurfaceExpr::App(f, a) = head {
                args.push(&**a);
                head_loc = Some(&**f);
                head = &f.value;
            }
            args.reverse();
            let mut out = Vec::new();
            if let Some(h) = head_loc {
                out.push(("fn".to_string(), h));
            }
            out.extend(
                args.into_iter()
                    .enumerate()
                    .map(|(i, a)| (format!("arg {}", i + 1), a)),
            );
            out
        }
        SurfaceExpr::Ann(x, _) => vec![("value".to_string(), &**x)],
        SurfaceExpr::Proj(x, _) => vec![("of".to_string(), &**x)],
        SurfaceExpr::Show(_, x) => vec![("from".to_string(), &**x)],
        SurfaceExpr::NamedArg(f, name, a) => vec![("fn".to_string(), &**f), (name.clone(), &**a)],
        SurfaceExpr::AnonymousCtor(es) | SurfaceExpr::ListLit(es) | SurfaceExpr::Tuple(es) => {
            numbered("item", es)
        }
        SurfaceExpr::Return(x) => vec![("value".to_string(), &**x)],
        SurfaceExpr::NestedAction(x) => vec![("action".to_string(), &**x)],
        SurfaceExpr::Range(lo, hi) => lo
            .iter()
            .map(|x| ("from".to_string(), &**x))
            .chain(hi.iter().map(|x| ("to".to_string(), &**x)))
            .collect(),
        SurfaceExpr::Calc(steps) => steps
            .iter()
            .enumerate()
            .map(|(i, s)| (format!("step {}", i + 1), &s.proof))
            .collect(),
        SurfaceExpr::CalcFrom(first, steps) => std::iter::once(("first".to_string(), &**first))
            .chain(
                steps
                    .iter()
                    .enumerate()
                    .map(|(i, s)| (format!("step {}", i + 1), &s.proof)),
            )
            .collect(),
        SurfaceExpr::Notation(n) => numbered("arg", &n.args),
        _ => Vec::new(),
    }
}

/// The operands of a top-level `∧`, `∨`, `&&` or `||` of a condition (flattened through the
/// same operator), or nothing.
fn condition_parts(e: &Located<SurfaceExpr>) -> Vec<&Located<SurfaceExpr>> {
    fn binary(e: &SurfaceExpr) -> Option<(&str, &Located<SurfaceExpr>, &Located<SurfaceExpr>)> {
        if let SurfaceExpr::App(f, b) = e {
            if let SurfaceExpr::App(op, a) = &f.value {
                if let SurfaceExpr::Var(name) = &op.value {
                    if matches!(name.as_str(), "∧" | "∨" | "&&" | "||") {
                        return Some((name.as_str(), &**a, &**b));
                    }
                }
            }
        }
        None
    }
    fn flatten<'a>(op: &str, e: &'a Located<SurfaceExpr>, out: &mut Vec<&'a Located<SurfaceExpr>>) {
        match binary(&e.value) {
            Some((o, a, b)) if o == op => {
                flatten(op, a, out);
                flatten(op, b, out);
            }
            _ => out.push(e),
        }
    }
    let mut out = Vec::new();
    if let Some((op, a, b)) = binary(&e.value) {
        flatten(op, a, &mut out);
        flatten(op, b, &mut out);
    }
    out
}

fn role_of(origin: BinderOrigin) -> BinderRole {
    match origin {
        BinderOrigin::Fun => BinderRole::Fun,
        BinderOrigin::Let => BinderRole::Let,
        BinderOrigin::Have => BinderRole::Have,
        BinderOrigin::Suffices => BinderRole::Suffices,
        BinderOrigin::Pattern => BinderRole::Pattern,
        BinderOrigin::Tactic => BinderRole::Tactic,
        BinderOrigin::Signature
        | BinderOrigin::Forall
        | BinderOrigin::Where
        | BinderOrigin::Declaration => BinderRole::Parameter,
    }
}

/// One parameter of a declaration: its name and the range of its binder record.
#[derive(Clone, Debug)]
pub struct Param {
    /// The name.
    pub name: String,
    /// The name's byte range.
    pub range: Bytes,
    /// The printed type, when known and free of unsolved metavariables.
    pub ty: Option<String>,
    /// The locals before it.
    pub before: Vec<VisibleBinding>,
}

/// What the graph is built over.
pub struct Input<'a> {
    /// The file's positions (and text).
    pub map: &'a PositionMap,
    /// The declaration's records.
    pub records: &'a Records<'a>,
    /// The declaration's error diagnostics with their byte ranges.
    pub errors: &'a [(Bytes, Diagnostic)],
    /// What the graph is of.
    pub scope: FlowScope,
    /// The term.
    pub term: &'a Located<SurfaceExpr>,
    /// The declaration's parameters (body graphs), as roots before the term.
    pub params: &'a [Param],
    /// The byte range of the declaration's header (where parameter binders are).
    pub header: Bytes,
    /// Where the next declaration starts: no node of this one runs past it (the parser's span
    /// of some terms runs on to the next command's keyword).
    pub limit: usize,
}

struct Builder<'a> {
    input: &'a Input<'a>,
    text: &'a str,
    nodes: Vec<Draft>,
    /// Part edges: (from, to, label).
    parts: Vec<(usize, usize, String)>,
    /// Binder name range → node.
    binder_nodes: HashMap<Bytes, usize>,
}

impl<'a> Builder<'a> {
    fn bytes_of(&self, e: &Located<SurfaceExpr>) -> Bytes {
        let b = self.input.map.span_to_bytes(&e.span);
        trim(self.text, (b.start, b.end.max(b.start)))
    }

    fn facts(&self, info: &Info) -> Facts {
        let records = self.input.records;
        let bindings = |lctx: &[oxilean_elab::info_tree::LocalContextEntry]| {
            lctx.iter()
                .map(|e| VisibleBinding {
                    name: e.name.to_string(),
                    ty: records.local_type(e),
                    introduced: false,
                })
                .collect::<Vec<_>>()
        };
        let bindings = |lctx: &[oxilean_elab::info_tree::LocalContextEntry]| {
            let mut out = bindings(lctx);
            if faults::active(AnalysisFault::SiblingScopeVisible) {
                for b in &records.binders {
                    let name = b.data.name.to_string();
                    if !out.iter().any(|v| v.name == name) {
                        out.push(VisibleBinding {
                            name,
                            ty: binder_type(b.data),
                            introduced: false,
                        });
                    }
                }
            }
            out
        };
        match &info.data {
            InfoData::TermInfo(t) => {
                let text = t.text.clone().unwrap_or_default();
                let ty_solved = !t.ty.as_ref().is_some_and(contains_mvar_approx);
                let solved = !contains_mvar_approx(&t.expr) && ty_solved;
                Facts {
                    outcome: FlowOutcome::Elaborated,
                    expr: text.expr,
                    ty: text.ty.filter(|_| ty_solved),
                    expected: text
                        .expected
                        .filter(|_| !t.expected.as_ref().is_some_and(contains_mvar_approx)),
                    bindings: bindings(&t.lctx),
                    solved,
                }
            }
            InfoData::NotElaborated(n) => Facts {
                outcome: FlowOutcome::NotElaborated {
                    form: n.form.to_string(),
                    cause: n.cause.clone(),
                },
                expr: None,
                ty: None,
                expected: None,
                bindings: bindings(&n.lctx),
                solved: false,
            },
            _ => Facts {
                outcome: FlowOutcome::Unknown,
                expr: None,
                ty: None,
                expected: None,
                bindings: Vec::new(),
                solved: false,
            },
        }
    }

    fn push(&mut self, mut draft: Draft, parent: Option<usize>, label: &str) -> usize {
        let id = self.nodes.len();
        if draft.bytes.1 > self.input.limit && draft.bytes.0 < self.input.limit {
            draft.bytes = trim(self.text, (draft.bytes.0, self.input.limit));
        }
        if let Some((_, range, _, _)) = &draft.binder {
            self.binder_nodes.entry(*range).or_insert(id);
        }
        self.nodes.push(Draft { parent, ..draft });
        if let Some(p) = parent {
            self.nodes[p].children.push(id);
            self.parts.push((p, id, label.to_string()));
        }
        id
    }

    fn draft(&self, kind: FlowNodeKind, bytes: Bytes, facts: Facts) -> Draft {
        Draft {
            kind,
            bytes,
            binder: None,
            parent: None,
            children: Vec::new(),
            bindings: facts.bindings,
            expr: facts.expr,
            ty: facts.ty,
            expected: facts.expected,
            outcome: facts.outcome,
            solved: facts.solved,
        }
    }

    fn record(&self, e: &Located<SurfaceExpr>) -> Option<&'a Info> {
        record_of(self.input.records, self.text, self.bytes_of(e))
    }

    /// The node of the term `e` (a part of `parent` labelled `label`), and its parts; `None` when
    /// the elaborator never reached it (no record): its nested constructs that have records then
    /// become parts of `parent`.
    fn term(&mut self, e: &Located<SurfaceExpr>, parent: Option<usize>, label: &str, role: Role) {
        let Some(info) = self.record(e) else {
            if let Some(p) = parent {
                self.nested(e, p, label);
            }
            return;
        };
        // The recorder's range: it holds the whole term (the parser's span of a term can stop
        // before its closing parenthesis).
        let bytes = info.stx_range;
        let facts = self.facts(info);
        match &e.value {
            SurfaceExpr::Lam(binders, body) => {
                self.lambda(binders, body, bytes, facts, parent, label, role);
            }
            SurfaceExpr::LamAlts(alts) => {
                let id = self.push(
                    self.draft(FlowNodeKind::Lambda, bytes, facts),
                    parent,
                    label,
                );
                for alt in alts {
                    let pats = alt
                        .rows
                        .iter()
                        .map(|row| {
                            row.iter()
                                .map(|p| self.span_text(&p.span))
                                .collect::<Vec<_>>()
                                .join(", ")
                        })
                        .collect::<Vec<_>>()
                        .join(" | ");
                    self.term(&alt.rhs, Some(id), &format!("| {pats} =>"), role.onward());
                }
            }
            SurfaceExpr::Let(name, _, val, body) => {
                let id = self.binding(name, BinderOrigin::Let, bytes, facts, parent, label);
                self.term(val, Some(id), "value", Role::Other);
                self.term(body, Some(id), "body", role.onward());
            }
            SurfaceExpr::LetPattern(pl) => {
                let mut draft = self.draft(FlowNodeKind::Binding, bytes, facts);
                let pb = self.input.map.span_to_bytes(&pl.pattern.span);
                let pr = trim(self.text, (pb.start, pb.end.max(pb.start)));
                let names: Vec<VisibleBinding> = self
                    .input
                    .records
                    .binders
                    .iter()
                    .filter(|b| b.range.0 >= pr.0 && b.range.1 <= pr.1)
                    .map(|b| VisibleBinding {
                        name: b.data.name.to_string(),
                        ty: binder_type(b.data),
                        introduced: true,
                    })
                    .collect();
                draft.binder = Some((self.slice(pr), pr, None, BinderRole::Let));
                draft.bindings.extend(names);
                let id = self.push(draft, parent, label);
                self.term(&pl.val, Some(id), "value", Role::Other);
                self.term(&pl.body, Some(id), "body", role.onward());
            }
            SurfaceExpr::Have(name, _, proof, body) => {
                let id = self.binding(name, BinderOrigin::Have, bytes, facts, parent, label);
                self.term(proof, Some(id), "proof", Role::Other);
                self.term(body, Some(id), "body", role.onward());
            }
            SurfaceExpr::Suffices(name, _, body) => {
                let id = self.binding(name, BinderOrigin::Suffices, bytes, facts, parent, label);
                self.term(body, Some(id), "body", role.onward());
            }
            SurfaceExpr::If(c, t, f) => {
                // A branch the elaborator stopped in is one node: its branch structure was not
                // built, so no condition, scrutinee or alternative is shown under it.
                let stopped = matches!(facts.outcome, FlowOutcome::NotElaborated { .. });
                let id = self.push(
                    self.draft(FlowNodeKind::Branch, bytes, facts),
                    parent,
                    label,
                );
                if stopped {
                    return;
                }
                let first = self.nodes.len();
                self.condition(c, id);
                self.term(t, Some(id), "then", role.onward());
                let else_parent =
                    if faults::active(AnalysisFault::ElseOnCondition) && first < self.nodes.len() {
                        first
                    } else {
                        id
                    };
                self.term(f, Some(else_parent), "else", role.onward());
            }
            SurfaceExpr::Match(s, arms) => {
                // A branch the elaborator stopped in is one node: its branch structure was not
                // built, so no condition, scrutinee or alternative is shown under it.
                let stopped = matches!(facts.outcome, FlowOutcome::NotElaborated { .. });
                let id = self.push(
                    self.draft(FlowNodeKind::Branch, bytes, facts),
                    parent,
                    label,
                );
                if stopped {
                    return;
                }
                self.term(s, Some(id), "match", Role::Scrutinee);
                for arm in arms {
                    let pat = self.span_text(&arm.pattern.span);
                    if let Some(g) = &arm.guard {
                        self.term(g, Some(id), &format!("| {pat} if"), Role::Other);
                    }
                    self.term(&arm.rhs, Some(id), &format!("| {pat} =>"), role.onward());
                }
            }
            SurfaceExpr::MultiMatch(m) => {
                // A branch the elaborator stopped in is one node: its branch structure was not
                // built, so no condition, scrutinee or alternative is shown under it.
                let stopped = matches!(facts.outcome, FlowOutcome::NotElaborated { .. });
                let id = self.push(
                    self.draft(FlowNodeKind::Branch, bytes, facts),
                    parent,
                    label,
                );
                if stopped {
                    return;
                }
                for s in &m.scrutinees {
                    self.term(&s.expr, Some(id), "match", Role::Scrutinee);
                }
                for alt in &m.alts {
                    let pats = alt
                        .rows
                        .iter()
                        .map(|row| {
                            row.iter()
                                .map(|p| self.span_text(&p.span))
                                .collect::<Vec<_>>()
                                .join(", ")
                        })
                        .collect::<Vec<_>>()
                        .join(" | ");
                    self.term(&alt.rhs, Some(id), &format!("| {pats} =>"), role.onward());
                }
            }
            SurfaceExpr::ByTactic(_) => {
                let mut draft = self.draft(FlowNodeKind::Other, bytes, facts);
                // The term of a `by` block is the admitted placeholder of its proof (OxiLean's
                // tactics build no proof terms): not shown as the block's value.
                if draft.outcome == FlowOutcome::Elaborated {
                    draft.outcome = FlowOutcome::TacticBlock;
                }
                draft.expr = None;
                draft.solved = false;
                self.push(draft, parent, label);
            }
            _ => {
                let kind = role.kind();
                let id = self.push(self.draft(kind, bytes, facts), parent, label);
                if role == Role::Condition {
                    let parts = condition_parts(e);
                    if !parts.is_empty() {
                        for part in parts {
                            self.term(part, Some(id), "part", Role::ConditionPart);
                        }
                        return;
                    }
                }
                self.nested(e, id, "");
            }
        }
    }

    fn condition(&mut self, c: &Located<SurfaceExpr>, branch: usize) {
        self.term(c, Some(branch), "if", Role::Condition);
    }

    /// The nested constructs of the value `e`, as parts of `parent`. `label` is the label of
    /// `e` itself (empty when `e` is `parent`'s own term): a construct found inside part `l` of
    /// `e` is labelled `l`, or `label` when that is not empty.
    fn nested(&mut self, e: &Located<SurfaceExpr>, parent: usize, label: &str) {
        if is_construct(&e.value) {
            // `e` is a construct without a record: not reached.
            return;
        }
        for (part_label, part) in value_parts(&e.value) {
            let l = if label.is_empty() {
                part_label
            } else {
                label.to_string()
            };
            if is_construct(&part.value) {
                self.term(part, Some(parent), &l, Role::Other);
            } else {
                self.nested(part, parent, &l);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn lambda(
        &mut self,
        binders: &[oxilean_parse::Binder],
        body: &Located<SurfaceExpr>,
        bytes: Bytes,
        facts: Facts,
        parent: Option<usize>,
        label: &str,
        role: Role,
    ) {
        if binders.is_empty() {
            let id = self.push(
                self.draft(FlowNodeKind::Lambda, bytes, facts),
                parent,
                label,
            );
            self.term(body, Some(id), "body", role.onward());
            return;
        }
        let mut visible = facts.bindings.clone();
        let mut facts = Some(facts);
        let mut from = bytes.0;
        let mut current = parent;
        let mut edge_label = label.to_string();
        for b in binders {
            let Some(rec) = self.input.records.binder_in(
                &b.name,
                bytes,
                from,
                &[BinderOrigin::Fun, BinderOrigin::Pattern],
            ) else {
                // The binder was not reached: the rest of the `fun` has no nodes.
                return;
            };
            from = rec.range.1;
            // A `_` is shown by the name the elaborator gave it (`x✝`, as Lean names it).
            let shown = rec.data.name.to_string();
            let range = match facts {
                Some(_) => bytes,
                None => (rec.range.0, bytes.1),
            };
            let ty = binder_type(rec.data);
            for v in &mut visible {
                v.introduced = false;
            }
            visible.push(VisibleBinding {
                name: shown.clone(),
                ty: ty.clone(),
                introduced: true,
            });
            let mut draft = match facts.take() {
                Some(f) => self.draft(FlowNodeKind::Lambda, range, f),
                None => Draft {
                    kind: FlowNodeKind::Lambda,
                    bytes: range,
                    binder: None,
                    parent: None,
                    children: Vec::new(),
                    bindings: Vec::new(),
                    expr: None,
                    ty: None,
                    expected: None,
                    outcome: FlowOutcome::PartOfEnclosing,
                    solved: true,
                },
            };
            draft.bindings = visible.clone();
            let name_range = if faults::active(AnalysisFault::LambdaBinderWholeRange) {
                range
            } else {
                rec.range
            };
            draft.binder = Some((shown, name_range, ty, BinderRole::Fun));
            let id = self.push(draft, current, &edge_label);
            current = Some(id);
            edge_label = "body".to_string();
        }
        if let Some(id) = current.filter(|_| facts.is_none()) {
            self.term(body, Some(id), "body", role.onward());
        }
    }

    fn binding(
        &mut self,
        name: &str,
        origin: BinderOrigin,
        bytes: Bytes,
        facts: Facts,
        parent: Option<usize>,
        label: &str,
    ) -> usize {
        let mut draft = self.draft(FlowNodeKind::Binding, bytes, facts);
        if let Some(rec) = self
            .input
            .records
            .binder_in(name, bytes, bytes.0, &[origin])
        {
            let ty = binder_type(rec.data);
            draft.bindings.push(VisibleBinding {
                name: name.to_string(),
                ty: ty.clone(),
                introduced: true,
            });
            draft.binder = Some((name.to_string(), rec.range, ty, role_of(origin)));
        }
        self.push(draft, parent, label)
    }

    fn span_text(&self, span: &oxilean_parse::Span) -> String {
        let b = self.input.map.span_to_bytes(span);
        self.slice((b.start, b.end.max(b.start)))
    }

    fn slice(&self, (s, e): Bytes) -> String {
        self.text
            .get(s..e)
            .unwrap_or_default()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// `r` without the whitespace at its ends.
fn trim(text: &str, (s, e): Bytes) -> Bytes {
    let Some(t) = text.get(s..e) else {
        return (s, e);
    };
    let lead = t.len() - t.trim_start().len();
    let trail = t.len() - t.trim_end().len();
    if lead + trail >= t.len() {
        return (s, s);
    }
    (s + lead, e - trail)
}

/// Builds the data-flow DAG of `input`.
pub fn build(input: &Input<'_>) -> BuiltDag {
    let text = input.map.text();
    let mut b = Builder {
        input,
        text,
        nodes: Vec::new(),
        parts: Vec::new(),
        binder_nodes: HashMap::new(),
    };
    // The parameters.
    for p in input.params {
        let mut bindings = p.before.clone();
        bindings.push(VisibleBinding {
            name: p.name.clone(),
            ty: p.ty.clone(),
            introduced: true,
        });
        let draft = Draft {
            kind: FlowNodeKind::Binding,
            bytes: p.range,
            binder: Some((p.name.clone(), p.range, p.ty.clone(), BinderRole::Parameter)),
            parent: None,
            children: Vec::new(),
            bindings,
            expr: None,
            ty: p.ty.clone(),
            expected: None,
            outcome: FlowOutcome::Elaborated,
            solved: p.ty.is_some(),
        };
        b.push(draft, None, "");
    }
    // The term.
    b.term(input.term, None, "", Role::Result);
    let scope_bytes = b
        .record(input.term)
        .map_or_else(|| b.bytes_of(input.term), |i| i.stx_range);
    let scope_bytes = if scope_bytes.1 > input.limit && scope_bytes.0 < input.limit {
        trim(text, (scope_bytes.0, input.limit))
    } else {
        scope_bytes
    };
    // The inputs of a tactic term: the locals it uses that it does not bind.
    if matches!(input.scope, FlowScope::TacticTerm { .. }) {
        let mut inputs: Vec<Bytes> = input
            .records
            .local_refs
            .iter()
            .filter(|r| r.range.0 >= scope_bytes.0 && r.range.1 <= scope_bytes.1)
            .filter(|r| !b.binder_nodes.contains_key(&r.def))
            .map(|r| r.def)
            .collect();
        inputs.sort_unstable();
        inputs.dedup();
        for def in inputs {
            let rec = input.records.binder_at(def);
            let name = rec.map_or_else(
                || text.get(def.0..def.1).unwrap_or_default().to_string(),
                |r| r.data.name.to_string(),
            );
            let ty = rec.and_then(|r| binder_type(r.data));
            let role = if def.0 >= input.header.0 && def.1 <= input.header.1 {
                BinderRole::Parameter
            } else {
                rec.map_or(BinderRole::Tactic, |r| role_of(r.data.origin))
            };
            let draft = Draft {
                kind: FlowNodeKind::Binding,
                bytes: def,
                binder: Some((name.clone(), def, ty.clone(), role)),
                parent: None,
                children: Vec::new(),
                bindings: vec![VisibleBinding {
                    name,
                    ty: ty.clone(),
                    introduced: true,
                }],
                expr: None,
                ty: ty.clone(),
                expected: None,
                outcome: FlowOutcome::Elaborated,
                solved: ty.is_some(),
            };
            b.push(draft, None, "");
        }
    }
    finish(b, scope_bytes)
}

fn finish(b: Builder<'_>, scope_bytes: Bytes) -> BuiltDag {
    let map = b.input.map;
    let n = b.nodes.len();
    let bytes: Vec<Bytes> = b.nodes.iter().map(|d| d.bytes).collect();
    let innermost = |r: Bytes| -> Option<usize> {
        bytes
            .iter()
            .enumerate()
            .filter(|(_, &(s, e))| s <= r.0 && r.1 <= e && s < e)
            .min_by_key(|(i, &(s, e))| (e - s, usize::MAX - i))
            .map(|(i, _)| i)
    };
    // Use edges: one per binding and using node.
    let mut uses: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for r in &b.input.records.local_refs {
        let Some(&from) = b.binder_nodes.get(&r.def) else {
            continue;
        };
        let inside_graph = (r.range.0 >= scope_bytes.0 && r.range.1 <= scope_bytes.1)
            || bytes.iter().any(|&(s, e)| s <= r.range.0 && r.range.1 <= e);
        if !inside_graph {
            continue;
        }
        let Some(to) = innermost(r.range) else {
            continue;
        };
        if to != from {
            *uses.entry((from, to)).or_insert(0) += 1;
        }
    }
    // Errors: per node (inside its range) and of the graph (in its range, in no node).
    let errors_in = |(s, e): Bytes| -> Vec<Diagnostic> {
        b.input
            .errors
            .iter()
            .filter(|((ds, de), _)| s <= *ds && *de <= e && ds < de)
            .map(|(_, d)| d.clone())
            .collect()
    };
    let node_errors: Vec<Vec<Diagnostic>> = bytes.iter().map(|&r| errors_in(r)).collect();
    let graph_errors: Vec<Diagnostic> = b
        .input
        .errors
        .iter()
        .filter(|((ds, de), _)| {
            let (ds, de) = (*ds, (*de).max(*ds + 1));
            let overlaps = ds < scope_bytes.1.max(scope_bytes.0 + 1) && scope_bytes.0 < de;
            let in_node = bytes.iter().any(|&(s, e)| s <= ds && de <= e && s < e);
            overlaps && !in_node
        })
        .map(|(_, d)| d.clone())
        .collect();
    // Completion, bottom-up (parts have larger ids than their construct).
    let mut complete = vec![false; n];
    for i in (0..n).rev() {
        let d = &b.nodes[i];
        let own = matches!(
            d.outcome,
            FlowOutcome::Elaborated | FlowOutcome::PartOfEnclosing
        ) && d.solved
            && node_errors[i].is_empty();
        complete[i] = own && d.children.iter().all(|&c| complete[c]);
    }
    // Edges, ordered per source: parts in source order, then uses.
    let mut order: Vec<usize> = vec![0; n];
    let mut edges = Vec::new();
    for (from, to, label) in &b.parts {
        edges.push(FlowEdge {
            from: *from,
            to: *to,
            kind: FlowEdgeKind::Part,
            label: label.clone(),
            order: order[*from],
            uses: 1,
        });
        order[*from] += 1;
    }
    for ((from, to), count) in uses {
        let label = b.nodes[from]
            .binder
            .as_ref()
            .map(|(name, ..)| name.clone())
            .unwrap_or_default();
        edges.push(FlowEdge {
            from,
            to,
            kind: FlowEdgeKind::Use,
            label,
            order: order[from],
            uses: count,
        });
        order[from] += 1;
    }
    let text = map.text();
    let nodes: Vec<FlowNode> = b
        .nodes
        .into_iter()
        .enumerate()
        .map(|(id, d)| FlowNode {
            id,
            kind: d.kind,
            text: text
                .get(d.bytes.0..d.bytes.1)
                .unwrap_or_default()
                .to_string(),
            range: convert::range(map, byte_range(d.bytes)),
            binder: d.binder.map(|(name, range, ty, origin)| FlowBinder {
                name,
                range: convert::range(map, byte_range(range)),
                ty,
                origin,
            }),
            parent: d.parent,
            children: d.children,
            bindings: d.bindings,
            expr: d.expr,
            ty: d.ty,
            expected: d.expected,
            outcome: d.outcome,
            is_complete: complete[id],
            errors: node_errors[id].clone(),
        })
        .collect();
    let roots: Vec<usize> = nodes
        .iter()
        .filter(|n| n.parent.is_none())
        .map(|n| n.id)
        .collect();
    let is_complete = graph_errors.is_empty() && roots.iter().all(|&r| complete[r]);
    BuiltDag {
        dag: DataFlowDag {
            scope: b.input.scope.clone(),
            range: convert::range(map, byte_range(scope_bytes)),
            nodes,
            roots,
            edges,
            errors: graph_errors,
            is_complete,
        },
        bytes,
    }
}

fn byte_range((start, end): Bytes) -> oxilean_parse::ByteRange {
    oxilean_parse::ByteRange { start, end }
}
