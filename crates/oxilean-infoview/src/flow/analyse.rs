//! The flow analysis of one declaration, made once per elaboration: its body graph (or why it
//! has none), the graphs of the term arguments of its tactics, its `do` blocks and its
//! elaborated header.

use super::build::{build, record_of, BuiltDag, Input, Param};
use super::records::{binder_type, Bytes, Records};
use super::signature;
use crate::convert;
use crate::protocol::{Diagnostic, ElaboratedSignature, FlowScope, VisibleBinding};
use oxilean_elab::frontend::{decl_terms, FileElab, Severity};
use oxilean_elab::info_tree::BinderOrigin;
use oxilean_parse::{Decl, Located, PositionMap, SurfaceExpr, TacticArg, TacticKind};

/// The data-flow state of a declaration's body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BodyFlow {
    /// The body is a term with term records: its graph.
    Graph(BuiltDag),
    /// The body is a `by` block.
    TacticProof,
    /// The command has no term body (`structure`, `axiom`, `namespace`, …).
    NoTerm,
    /// The body is a term the elaborator did not reach: the declaration's first error.
    NotReached(String),
    /// The body is a term OxiLean records no term information for: the construct.
    NoTermInformation(String),
    /// The file was elaborated without term information.
    NotRecorded,
}

/// A term argument of a tactic.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TacticTerm {
    /// Its byte range.
    pub bytes: Bytes,
    /// The tactic's name.
    pub tactic: String,
    /// Its graph, when it has term records.
    pub graph: Option<BuiltDag>,
}

/// The flow analysis of one declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclFlows {
    /// The body.
    pub body: BodyFlow,
    /// The term arguments of its tactics, in source order.
    pub tactic_terms: Vec<TacticTerm>,
    /// The byte ranges of the `do` blocks the parser read in it.
    pub do_blocks: Vec<Bytes>,
    /// The header as elaborated (`None` without term information or without a header).
    pub signature: Option<ElaboratedSignature>,
}

/// The parameters, the type and the value of a declaration's surface.
pub struct Parts<'a> {
    /// The parameters as written.
    pub binders: &'a [oxilean_parse::Binder],
    /// The type, when written.
    pub ty: Option<&'a Located<SurfaceExpr>>,
    /// The value (term body), when there is one.
    pub val: Option<&'a Located<SurfaceExpr>>,
    /// Whether the command has method definitions OxiLean records nothing for.
    pub methods: bool,
}

/// The parts of `decl`.
pub fn parts(decl: &Decl) -> Parts<'_> {
    match decl {
        Decl::Definition {
            binders, ty, val, ..
        } => Parts {
            binders,
            ty: ty.as_ref(),
            val: Some(val),
            methods: false,
        },
        Decl::Theorem {
            binders, ty, proof, ..
        } => Parts {
            binders,
            ty: Some(ty),
            val: Some(proof),
            methods: false,
        },
        Decl::Axiom { binders, ty, .. } => Parts {
            binders,
            ty: Some(ty),
            val: None,
            methods: false,
        },
        Decl::InstanceDecl {
            binders,
            ty,
            val,
            defs,
            ..
        } => Parts {
            binders,
            ty: Some(ty),
            val: val.as_ref(),
            methods: val.is_none() && !defs.is_empty(),
        },
        _ => Parts {
            binders: &[],
            ty: None,
            val: None,
            methods: false,
        },
    }
}

/// The byte range of a surface node, without the whitespace at its ends.
pub fn bytes_of(map: &PositionMap, e: &Located<SurfaceExpr>) -> Bytes {
    let b = map.span_to_bytes(&e.span);
    let (s, e) = (b.start, b.end.max(b.start));
    let Some(t) = map.text().get(s..e) else {
        return (s, e);
    };
    let lead = t.len() - t.trim_start().len();
    let trail = t.len() - t.trim_end().len();
    if lead + trail >= t.len() {
        (s, s)
    } else {
        (s + lead, e - trail)
    }
}

/// Every `do` block of `e` (nested ones and those inside `by` blocks included).
fn collect_do(map: &PositionMap, e: &Located<SurfaceExpr>, out: &mut Vec<Bytes>) {
    match &e.value {
        SurfaceExpr::Do(_) => out.push(bytes_of(map, e)),
        SurfaceExpr::ByTactic(block) => {
            for t in block.terms() {
                collect_do(map, t, out);
            }
        }
        _ => {}
    }
    for c in e.value.children() {
        collect_do(map, c, out);
    }
}

/// The header of a declaration: from its start to its type (or its value, or its end).
fn header(map: &PositionMap, start: usize, end: usize, p: &Parts<'_>) -> Bytes {
    let stop =
        p.ty.map(|t| bytes_of(map, t).0)
            .or_else(|| p.val.map(|v| bytes_of(map, v).0))
            .unwrap_or(end);
    (start, stop.max(start))
}

/// The parameters of a declaration, from its binder records (in the order written; none from
/// the first one the elaborator did not reach).
pub fn params(
    records: &Records<'_>,
    header: Bytes,
    binders: &[oxilean_parse::Binder],
) -> Vec<Param> {
    let mut out = Vec::new();
    let mut from = header.0;
    for b in binders {
        let Some(rec) = records.binder_in(
            &b.name,
            header,
            from,
            &[
                BinderOrigin::Forall,
                BinderOrigin::Fun,
                BinderOrigin::Signature,
            ],
        ) else {
            break;
        };
        from = rec.range.1;
        out.push(Param {
            name: b.name.clone(),
            range: rec.range,
            ty: binder_type(rec.data),
            before: rec
                .data
                .lctx
                .iter()
                .map(|e| VisibleBinding {
                    name: e.name.to_string(),
                    ty: records.local_type(e),
                    introduced: false,
                })
                .collect(),
        });
    }
    out
}

/// The flow analysis of declaration `index` of `file`.
pub fn analyse(file: &FileElab, index: usize) -> Option<DeclFlows> {
    let decl = file.decls.get(index)?;
    let terms = decl_terms(file, index)?;
    let records = Records::new(terms.tree);
    let map = &file.positions;
    let text = map.text();
    let errors: Vec<(Bytes, Diagnostic)> = file
        .diagnostics
        .iter()
        .filter(|d| d.decl == Some(index) && d.severity == Severity::Error)
        .map(|d| ((d.bytes.start, d.bytes.end), convert::diagnostic(map, d)))
        .collect();
    let first_error = errors.first().map(|(_, d)| d.message.clone());
    let p = parts(&decl.surface);
    let limit = file
        .decls
        .iter()
        .map(|d| d.bytes.start)
        .filter(|&s| s > decl.bytes.start)
        .min()
        .unwrap_or(usize::MAX);
    let head = header(map, decl.bytes.start, decl.bytes.end, &p);
    let mut do_blocks = Vec::new();
    for e in decl.surface.exprs() {
        collect_do(map, e, &mut do_blocks);
    }
    do_blocks.sort_unstable();
    do_blocks.dedup();
    let signature = if file.term_info {
        signature::elaborated(&records, map, head, &p, &errors)
    } else {
        None
    };
    let params = params(&records, head, p.binders);
    let body = if !file.term_info {
        if p.val.is_some() || p.methods {
            BodyFlow::NotRecorded
        } else {
            BodyFlow::NoTerm
        }
    } else {
        match p.val {
            None if p.methods => BodyFlow::NoTermInformation("instance methods".to_string()),
            None => BodyFlow::NoTerm,
            Some(v) if matches!(v.value, SurfaceExpr::ByTactic(_)) => BodyFlow::TacticProof,
            Some(v) => match record_of(&records, text, bytes_of(map, v)) {
                Some(_) => BodyFlow::Graph(build(&Input {
                    map,
                    records: &records,
                    errors: &errors,
                    scope: FlowScope::DeclarationBody,
                    term: v,
                    params: &params,
                    header: head,
                    limit,
                })),
                // No record for the body: with an error, the elaborator stopped before it;
                // without one, it recorded nothing for it (never claimed as "not reached").
                None => match first_error.clone() {
                    Some(e) => BodyFlow::NotReached(e),
                    None => BodyFlow::NoTermInformation("declaration body".to_string()),
                },
            },
        }
    };
    // The term arguments of the tactics, once each (the blocks list nested blocks too).
    let mut seen = std::collections::HashSet::new();
    let mut tactic_terms = Vec::new();
    for block in &decl.tactic_blocks {
        for written in block.tactics() {
            let TacticKind::Call(call) = &written.node.kind else {
                continue;
            };
            for arg in &call.args {
                let TacticArg::Term(t) = arg else {
                    continue;
                };
                let surface = bytes_of(map, t);
                let found = record_of(&records, text, surface);
                let bytes = found.map_or(surface, |i| i.stx_range);
                if !seen.insert(bytes) {
                    continue;
                }
                let graph = if file.term_info {
                    found.map(|_| {
                        build(&Input {
                            map,
                            records: &records,
                            errors: &errors,
                            scope: FlowScope::TacticTerm {
                                tactic: call.name.clone(),
                            },
                            term: t,
                            params: &[],
                            header: head,
                            limit,
                        })
                    })
                } else {
                    None
                };
                tactic_terms.push(TacticTerm {
                    bytes,
                    tactic: call.name.clone(),
                    graph,
                });
            }
        }
    }
    tactic_terms.sort_by_key(|t| t.bytes);
    Some(DeclFlows {
        body,
        tactic_terms,
        do_blocks,
        signature,
    })
}
