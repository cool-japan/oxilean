//! Gates G-g, G-h, G-i and the D-f check of the data-flow DAG and the two flow slots (step 3b).
//!
//! The expectations, each by name (a violation names the one it breaks):
//! - `gg_oracle_binders`: on every fixture of `oxilean-elab/tests/fixtures/steps/`, each binder
//!   real Lean records (`.terms.jsonl`, `rec: binder`, `kind: local`) is classified, by its
//!   recorded facts and the graph alone: `in_tactic`, `pattern`, `no_declaration` (OxiLean's
//!   parser read no declaration there), `declaration_without_graph` (the body has no graph: a
//!   tactic proof, a body the elaborator did not reach), `header_type` (a `∀`/`∃` binder in the
//!   declaration's type, which has no node), `inside_not_elaborated` (inside a node whose
//!   outcome is `not_elaborated`), or `node`: exactly one binding or lambda node with its name
//!   and range. A binder in none of the classes is a violation; the class counts are pinned.
//! - `gg_if_match_structure`: each `if` and `match` real Lean records (`termIfThenElse`,
//!   `Lean.Parser.Term.match`) inside a graph is one node at its range: elaborated, a `branch`
//!   whose part edges are `if` (to a `condition`) / `match` (to a `match_scrutinee`) first, then
//!   `then` and `else` / one `| pattern =>` per alternative; not elaborated, one
//!   `not_elaborated` node with its cause and no branch parts. The same on inline sources
//!   where OxiLean elaborates `if` and `match`. Counts pinned.
//! - `gg_structure`: in every graph, ids are dense, every edge joins existing nodes, a part's
//!   range lies inside its construct's, `parent`/`children` are the part edges, roots are the
//!   nodes without a parent, and no cycle runs through any edges.
//! - `gg_visible_scope`: at every node of a body graph, each visible local is a parameter or a
//!   name bound by the node or one of its ancestors (never a sibling scope's).
//! - `gg_hand_goldens`: three hand-written graphs (s18 `compose`, s01 `twice`, the inline
//!   `pick` with an elaborated `if`).
//! - `gh_current_node`: the current node at chosen positions (a line with `α`, a position
//!   between two parameters, a position between a `have` and its body, a lambda's body).
//! - `gh_effect_slot_positions`: the effect slot in a `do` block of s13 and s14, at v12 24:19
//!   and 45:14, at every byte of every `do` term of real Lean's records of v12, s13, s14, in a term
//!   proof, in a tactic proof and in an unparsed command; the data slot's state at the same
//!   places.
//! - `df_built_once_per_declaration`: a session analyses each declaration once over many
//!   cursor moves, and again only after the file changes.
//!
//! - `signature`: the header as elaborated (s18 `compose`), and named where the elaborator
//!   stopped in it (s01 `exists_succ`).
//!
//! Planted faults (`dag::faults`): `ElseOnCondition` breaks `gg_if_match_structure`,
//! `gg_structure` and `gg_hand_goldens`; `SiblingScopeVisible` breaks `gg_visible_scope`;
//! `LambdaBinderWholeRange` breaks `gg_oracle_binders`; `OutermostFlowNode` breaks
//! `gh_current_node`; `DoNotApplicable` breaks `gh_effect_slot_positions`; `FlowCacheBypass`
//! breaks `df_built_once_per_declaration`; `SignatureIgnoresStops` breaks `signature`.

mod common;
mod data_gate;

use common::{fixture_names, source};
use oxilean_elab::frontend::{elaborate_source, environment, EnvSetup, FileElab, FrontendOptions};
use oxilean_infoview::dag::{with_fault, AnalysisFault};
use oxilean_infoview::flow::{innermost_decl, slots_at, BodyFlow, BuiltDag, FlowGraphs};
use oxilean_infoview::protocol::{
    DataFlowDag, DataFlowSlot, EffectFlowSlot, FlowEdgeKind, FlowNodeKind, FlowOutcome,
    NotApplicableReason, Position, UnsupportedCause,
};
use oxilean_infoview::session::{FileSession, SessionOptions};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};

// Not elaborated, by name: every `if`/`match` of the fixtures that has a graph is one
// `not_elaborated` node (pinned in `PINNED_IF_MATCH`); none is elaborated there.

/// `src` elaborated with term information (as a session does).
fn elab(src: &str) -> FileElab {
    let (mut env, _) = environment(EnvSetup::Prelude);
    let mut options = FrontendOptions::default();
    options.timing = false;
    options.term_info = true;
    elaborate_source(src, &mut env, &options)
}

/// The oracle records of fixture `name` with `rec` = `kind`.
fn records(name: &str, rec: &str) -> Vec<Value> {
    let path = common::fixtures_dir().join(format!("{name}.terms.jsonl"));
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|v| v["rec"] == rec)
        .collect()
}

fn byte_range(v: &Value) -> (usize, usize) {
    let b = &v["range"]["byte"];
    (
        b[0].as_u64().unwrap_or(0) as usize,
        b[1].as_u64().unwrap_or(0) as usize,
    )
}

fn lsp(v: &Value) -> ((u64, u64), (u64, u64)) {
    let r = &v["range"];
    let p = |k: &str| {
        (
            r[k]["line"].as_u64().unwrap_or(0),
            r[k]["character"].as_u64().unwrap_or(0),
        )
    };
    (p("start"), p("end"))
}

/// The body graph of the declaration holding byte `byte`, with its index.
fn body_graph(file: &FileElab, graphs: &mut FlowGraphs, byte: usize) -> Result<BuiltDag, String> {
    let Some(index) = innermost_decl(file, byte) else {
        return Err("no_declaration".to_string());
    };
    match graphs.decl(file, index).map(|f| &f.body) {
        Some(BodyFlow::Graph(g)) => Ok(g.clone()),
        Some(BodyFlow::TacticProof) => Err("without_graph:tactic_proof".to_string()),
        Some(BodyFlow::NotReached(_)) => Err("without_graph:not_reached".to_string()),
        Some(BodyFlow::NoTerm) => Err("without_graph:no_term".to_string()),
        Some(BodyFlow::NoTermInformation(_)) => {
            Err("without_graph:no_term_information".to_string())
        }
        Some(BodyFlow::NotRecorded) => Err("without_graph:not_recorded".to_string()),
        None => Err("without_graph:no_analysis".to_string()),
    }
}

/// Every graph of `file`: body graphs and the graphs of tactic terms.
fn all_graphs(file: &FileElab) -> Vec<(String, BuiltDag)> {
    let mut graphs = FlowGraphs::new();
    let mut out = Vec::new();
    for i in 0..file.decls.len() {
        let name = file.decls[i].name.clone().unwrap_or_default();
        let Some(flows) = graphs.decl(file, i) else {
            continue;
        };
        if let BodyFlow::Graph(g) = &flows.body {
            out.push((format!("{name} (body)"), g.clone()));
        }
        for t in &flows.tactic_terms {
            if let Some(g) = &t.graph {
                out.push((format!("{name} (term of {})", t.tactic), g.clone()));
            }
        }
    }
    out
}

/// The structural rules of `gg_structure`, as violations.
fn structure_violations(what: &str, built: &BuiltDag) -> Vec<String> {
    let dag = &built.dag;
    let n = dag.nodes.len();
    let mut out = Vec::new();
    for (i, node) in dag.nodes.iter().enumerate() {
        if node.id != i {
            out.push(format!("{what}: node at index {i} has id {}", node.id));
        }
    }
    if built.bytes.len() != n {
        out.push(format!(
            "{what}: {} byte ranges for {n} nodes",
            built.bytes.len()
        ));
        return out;
    }
    let mut parent_of = vec![None; n];
    for e in &dag.edges {
        if e.from >= n || e.to >= n {
            out.push(format!(
                "{what}: edge {} -> {} leaves the graph",
                e.from, e.to
            ));
            continue;
        }
        if e.kind == FlowEdgeKind::Part {
            let (p, c) = (built.bytes[e.from], built.bytes[e.to]);
            if !(p.0 <= c.0 && c.1 <= p.1) {
                out.push(format!(
                    "{what}: part {} {c:?} not inside {} {p:?}",
                    e.to, e.from
                ));
            }
            if parent_of[e.to].replace(e.from).is_some() {
                out.push(format!("{what}: node {} is a part twice", e.to));
            }
        }
    }
    for (i, node) in dag.nodes.iter().enumerate() {
        if node.parent != parent_of[i] {
            out.push(format!(
                "{what}: node {i} parent {:?}, part edges say {:?}",
                node.parent, parent_of[i]
            ));
        }
        let kids: Vec<usize> = dag
            .edges
            .iter()
            .filter(|e| e.kind == FlowEdgeKind::Part && e.from == i)
            .map(|e| e.to)
            .collect();
        if node.children != kids {
            out.push(format!(
                "{what}: node {i} children {:?} vs {kids:?}",
                node.children
            ));
        }
    }
    let roots: Vec<usize> = (0..n).filter(|i| parent_of[*i].is_none()).collect();
    if dag.roots != roots {
        out.push(format!("{what}: roots {:?} vs {roots:?}", dag.roots));
    }
    // No cycle through any edges (Kahn).
    let mut indegree = vec![0usize; n];
    for e in dag.edges.iter().filter(|e| e.from < n && e.to < n) {
        indegree[e.to] += 1;
    }
    let mut ready: Vec<usize> = (0..n).filter(|i| indegree[*i] == 0).collect();
    let mut seen = 0;
    while let Some(i) = ready.pop() {
        seen += 1;
        for e in dag.edges.iter().filter(|e| e.from == i && e.to < n) {
            indegree[e.to] -= 1;
            if indegree[e.to] == 0 {
                ready.push(e.to);
            }
        }
    }
    if seen != n {
        out.push(format!("{what}: a cycle runs through {} nodes", n - seen));
    }
    out
}

fn all_structure_violations() -> (usize, Vec<String>) {
    let mut violations = Vec::new();
    let mut graphs = 0;
    for name in fixture_names() {
        let file = elab(&source(&name));
        for (what, g) in all_graphs(&file) {
            graphs += 1;
            violations.extend(structure_violations(&format!("{name} {what}"), &g));
        }
    }
    for src in INLINE {
        let file = elab(src);
        for (what, g) in all_graphs(&file) {
            graphs += 1;
            violations.extend(structure_violations(&format!("inline {what}"), &g));
        }
    }
    (graphs, violations)
}

#[test]
fn gg_structure() {
    if crate::data_gate::absent() {
        return;
    }
    let (graphs, violations) = all_structure_violations();
    assert!(
        violations.is_empty(),
        "gg_structure:\n{}",
        violations.join("\n")
    );
    assert_eq!(graphs, PINNED_GRAPHS, "gg_structure: graph count");
}

#[test]
fn gg_structure_fault_else_on_condition() {
    let (_, violations) = with_fault(AnalysisFault::ElseOnCondition, all_structure_violations);
    assert!(
        !violations.is_empty(),
        "ElseOnCondition must break gg_structure"
    );
}

/// The number of graphs over the fixtures and the inline sources: 4 inline, and by fixture
/// family `s` 69, `gk` 94, `p` 66, `r` 9, `v` 119 (re-measured 2026-12-06; the earlier pin, 73,
/// covered the `s` fixtures only, the other families were added later).
/// Fixer round 3 (`tui-r3-parse`): 397. The `r3_` fixtures add their term bodies, and a
/// term-mode body after `have`/`let`/`suffices` on the next line is read as Lean reads it
/// (`gk04`, `gk12`, `s18`, `v11` declarations that did not parse before).
/// Fixer round 3 (`tui-r3-parse2`): 420. Its five `r3_` fixtures add their term bodies, and the
/// commands of `s16_structures`' `namespace Point … end Point` stay commands around a command
/// that does not parse (flat scopes).
/// Round 3e (`tui-r3-fix1`): 554. The `r3e_` acceptance fixtures add 134 graphs; without them
/// the count is 420, the earlier pin; `r3e_duplicate_name` 4 of them (the bodies of the first
/// declarations; the declarations declared again stop before their header, as in Lean).
/// Round 3 (`tui-r3-fix2`, D3): 550. Eight structures (`r3e_d1a` `Pair2`, `r3e_d3` `Span`,
/// `Witness`, `Wide`, `Opts`, `s14` `Config`, `s18` `Pair`, `v11` `Pair`) are named outcomes at
/// their name, so their field types and defaults no longer give a graph.
/// Round 3 (`tui-r3-fix2`, after steps 5 and 6): 593. The class fixtures `r3f_*` add 43 graphs
/// (the declarations they elaborate; their structures, classes, inductives and the declarations
/// that use them stop before the body).
/// Round 3 (`tui-r3-fix3`): 642. The class fixtures `r3g_*` add 49 graphs (the declarations
/// they elaborate); no earlier fixture moved (measured with them set aside: 593).
/// `tui-r3-parse3`: 670. 643 with the `r3h_*` fixtures set aside: the one more is a declaration
/// read since S2-02 / S2-03 (the `do` definitions, `r3e_d3_structure`'s instance, `v10
/// also_fine`); the `r3h_*` fixtures add 27 graphs (the declarations OxiLean reads in them).
/// `tui-r3-fix4`: 749. The `r3i_*` fixtures add 79 graphs (the declarations OxiLean elaborates
/// in them); no earlier fixture moved (measured with them set aside: 670).
/// `tui-r3-release`: 774. The `r3j_*` fixtures add 25 graphs (the declarations OxiLean
/// elaborates in them).
const PINNED_GRAPHS: usize = 774;

fn oracle_binder_classes() -> (BTreeMap<String, usize>, Vec<String>) {
    let mut classes: BTreeMap<String, usize> = BTreeMap::new();
    let mut violations = Vec::new();
    for name in fixture_names() {
        let src = source(&name);
        let file = elab(&src);
        let mut graphs = FlowGraphs::new();
        for b in records(&name, "binder") {
            if b["kind"] != "local" {
                continue;
            }
            let class = if b["in_tactic"] == true {
                "in_tactic".to_string()
            } else if b["pattern"] == true {
                "pattern".to_string()
            } else {
                let range = byte_range(&b);
                let bname = b["name"].as_str().unwrap_or_default();
                match body_graph(&file, &mut graphs, range.0) {
                    Err(why) => why.split(' ').next().unwrap_or_default().to_string(),
                    Ok(g) => {
                        let want = lsp(&b);
                        let hits = g
                            .dag
                            .nodes
                            .iter()
                            .filter(|n| {
                                matches!(n.kind, FlowNodeKind::Binding | FlowNodeKind::Lambda)
                            })
                            .filter(|n| {
                                n.binder.as_ref().is_some_and(|fb| {
                                    let r = &fb.range;
                                    fb.name == bname
                                        && (
                                            (r.start.line as u64, r.start.character as u64),
                                            (r.end.line as u64, r.end.character as u64),
                                        ) == want
                                })
                            })
                            .count();
                        let inside = |pred: &dyn Fn(&FlowOutcome) -> bool| {
                            g.dag.nodes.iter().any(|n| {
                                let r = g.bytes[n.id];
                                r.0 <= range.0 && range.1 <= r.1 && pred(&n.outcome)
                            })
                        };
                        if hits == 1 {
                            "node".to_string()
                        } else if hits > 1 {
                            violations
                                .push(format!("{name}: binder {bname} {range:?}: {hits} nodes"));
                            "violation".to_string()
                        } else if inside(&|o| matches!(o, FlowOutcome::NotElaborated { .. })) {
                            "inside_not_elaborated".to_string()
                        } else if !inside(&|_| true)
                            && g.dag.nodes.iter().any(|n| g.bytes[n.id].0 > range.0)
                        {
                            "header_type".to_string()
                        } else {
                            violations.push(format!(
                                "{name}: binder {bname} {range:?} has no node and no class"
                            ));
                            "violation".to_string()
                        }
                    }
                }
            };
            *classes.entry(class).or_default() += 1;
        }
    }
    (classes, violations)
}

/// The pinned binder classes of `gg_oracle_binders`, over every fixture family (re-measured
/// 2026-12-06; the `s` part is unchanged from the earlier pin, which covered `s` only). Checked
/// against Lean's `binder` records: `in_tactic` (149 = `gk` 52 + `p` 23 + `r` 4 + `s` 31 + `v` 39)
/// and `pattern` (20 = `gk` 1 + `s` 14 + `v` 5) equal the records' own flags; the other 1193
/// local binders of Lean's records are the remaining classes. Fixer round 3 (`tui-r3-parse`):
/// re-measured with the `r3_` fixtures (`in_tactic` 172, `pattern` 20, as the records' flags).
/// Fixer round 3 (`tui-r3-parse2`): re-measured with its five `r3_` fixtures (`in_tactic` 172,
/// `pattern` 23, as the records' flags: the alternatives of `r3_scope_errors` `Geo.dbl` and of
/// the `mutual` block of `r3_unread_commands`). Round 3e (`tui-r3-fix1`): re-measured with the
/// `r3e_` fixtures; without them every class has the earlier pin's count.
const PINNED_BINDER_CLASSES: &[(&str, usize)] = &[
    // A `fun` binder inside the declaration's type (s01 `comp_apply_term`, s18 `id_fun`, 3 `gk`).
    // Fixer round 3: + 17, the binders of the binder notations of `r3_binder_notations`'
    // statements (`∃ x > 0, …`, `∃ x y, …`), expanded as Lean expands them.
    // Round 3e (`tui-r3-fix1`): + 4, the `r3e_` fixtures.
    // `tui-r3-fix4`: + 1, the `r3i_` fixtures (no earlier fixture moved, measured with
    // them set aside).
    ("header_type", 27),
    // Round 3e (`tui-r3-fix1`): + 11, the `r3e_` fixtures.
    // Round 3 (`tui-r3-fix2`): + 9, the `r3f_` fixtures (as the records' flags).
    // Round 3 (`tui-r3-fix3`): + 4, the `r3g_` fixtures (no earlier fixture moved, measured with them set aside).
    // `tui-r3-parse3`: + 1, `r3h_lit_tactic`'s `have s` (no earlier fixture moved).
    // `tui-r3-fix4`: + 1, the `r3i_` fixtures (no earlier fixture moved, measured with
    // them set aside).
    // `tui-r3-release`: + 1, the `r3j_` fixtures.
    ("in_tactic", 199),
    // Fixer round 3: binders inside a node OxiLean did not elaborate (`h ▸ e`, the order
    // notations of `r3_binder_notations`).
    // Round 3e (`tui-r3-fix1`): + 2, the `r3e_` fixtures.
    // `tui-r3-parse3`: + 16, the `r3h_` fixtures (binders inside the `do` blocks and `where`
    // fields OxiLean reads now and does not elaborate; no earlier fixture moved).
    ("inside_not_elaborated", 22),
    // OxiLean's parser read no declaration there (s13/s14 `do` code, s18 `addThree`, `v` `do`
    // code and `where` clauses, …): `s` 34, `gk` 9, `v` 29.
    // Fixer round 3: 57 (the term-mode bodies now read; the `r3_` declarations Lean continues
    // and OxiLean does not read, `r3_unclosed_bracket` `a`/`c`).
    // `tui-r3-parse2`: 70 (the commands of its `r3_` fixtures OxiLean's parser does not read:
    // the `mutual` block, the declarations left open before the next one, the equation-style
    // definitions).
    // Round 3e (`tui-r3-fix1`): + 1, the `r3e_` fixtures.
    // Round 3 (`tui-r3-fix2`): + 4, the equation-style definitions of the `r3f_` fixtures.
    // `tui-r3-parse3`: - 16 (S2-02 and S2-03: the `do` definitions of `s13`, `s14`, `v12`, the
    // anonymous `instance … where` of `r3e_d3_structure` and `v10 also_fine` are read now; 59
    // measured with the `r3h_` fixtures set aside), + 4, the commands of the `r3h_` fixtures
    // OxiLean does not parse (a literal error, `s!`).
    // `tui-r3-fix4`: + 1, the `r3i_` fixtures (no earlier fixture moved, measured with
    // them set aside).
    ("no_declaration", 64),
    // `s` 46, `gk` 51, `p` 4, `v` 11 before fixer round 3; 184 after `tui-r3-parse`, 196 after
    // `tui-r3-parse2`.
    // Round 3e (`tui-r3-fix1`): + 210, the `r3e_` fixtures.
    // `r3e_duplicate_name`: + 2 (`p`, `hp` of the first `t1`; the declarations declared again
    // elaborate nothing, and Lean records no binder of theirs).
    // Round 3 (`tui-r3-fix2`, D3): - 3, binders inside structures that are now a named outcome
    // at their name (the body is not reached).
    // Round 3 (`tui-r3-fix2`): + 59, the `r3f_` fixtures and the declarations steps 5 and 6
    // check now.
    // Round 3 (`tui-r3-fix3`): + 17, the `r3g_` fixtures (no earlier fixture moved).
    // `tui-r3-parse3`: + 46, the `r3h_` fixtures (no earlier fixture moved).
    // `tui-r3-fix4`: + 95, the `r3i_` fixtures (no earlier fixture moved, measured with
    // them set aside).
    // `tui-r3-release`: + 19, the `r3j_` fixtures.
    ("node", 641),
    // Round 3 (`tui-r3-fix2`): + 1, the pattern variable `a` of `r3f_indexed_self` `Vec.head`.
    // `tui-r3-parse3`: + 1, a pattern variable of the `r3h_` fixtures.
    // `tui-r3-fix4`: + 1, the `r3i_` fixtures (no earlier fixture moved, measured with
    // them set aside).
    ("pattern", 26),
    // Structures, instances with methods: no term body (`s` 7, `gk` 2, `p` 3, `v` 2).
    // `tui-r3-parse2`: 30 (the binders of its `r3_` fixtures' commands without a term body:
    // `variable`, `include` / `omit`, `attribute`, `universe`, the inductive type).
    // Round 3e (`tui-r3-fix1`): + 30, the `r3e_` fixtures.
    // Round 3 (`tui-r3-fix2`): + 22, the structures, classes and inductives of the `r3f_`
    // fixtures, now named outcomes, and their `variable` commands.
    // Round 3 (`tui-r3-fix3`): + 9, the `r3g_` fixtures: the `#`-commands and the structures (no earlier
    // fixture moved).
    // `tui-r3-parse3`: + 6, the classes and instance fields of `r3h_where_fields` (no earlier
    // fixture moved).
    ("without_graph:no_term", 97),
    // An `instance … where` whose methods have no term records (`tui-r3-parse3`): 1 of
    // `r3e_d3_structure` (its anonymous instance, read since S2-02), 3 of `r3h_where_fields`.
    ("without_graph:no_term_information", 4),
    // The elaborator stopped before the body (a missing `+`, `≤`, `IO`, `Option`, …): `s` 15,
    // `v` 15.
    // Fixer round 3: 37; `tui-r3-parse2`: 43.
    // Round 3e (`tui-r3-fix1`): + 19, the `r3e_` fixtures.
    // Round 3 (`tui-r3-fix2`, D3): + 3, the same binders.
    // Round 3 (`tui-r3-fix2`): + 37, the declarations of the `r3f_` fixtures that use one
    // OxiLean did not elaborate, or a universe parameter.
    // Round 3 (`tui-r3-fix3`): + 2, the `r3g_` fixtures (no earlier fixture moved).
    // `tui-r3-parse3`: + 13, the binders of the `do` definitions of `s13`, `s14`, `v12` and of
    // `r3e_d3_structure` read since S2-02 (their bodies not reached: `IO`, `Option`, …; 117
    // measured with the `r3h_` fixtures set aside); + 12, the `r3h_` fixtures.
    // `tui-r3-fix4`: + 4, the `r3i_` fixtures (no earlier fixture moved, measured with
    // them set aside).
    ("without_graph:not_reached", 133),
    // `s` 168, `gk` 305, `p` 178, `r` 18, `v` 291 before fixer round 3; 1017 after it (the
    // tactic proofs of the `r3_` fixtures); 1038 after `tui-r3-parse2` (the tactic proofs of
    // its five `r3_` fixtures).
    // Round 3e (`tui-r3-fix1`): + 176, the `r3e_` fixtures.
    // Round 3 (`tui-r3-fix2`): + 23, the tactic proofs of the `r3f_` fixtures.
    // Round 3 (`tui-r3-fix3`): + 98, the tactic proofs of the `r3g_` fixtures (no earlier fixture moved).
    // `tui-r3-parse3`: + 2, `p` and `hp` of `v10_unterminated_string also_fine`, read since S2-03.
    // `tui-r3-fix4`: + 32, the `r3i_` fixtures (no earlier fixture moved, measured with
    // them set aside).
    // `tui-r3-release`: + 68, the tactic proofs of the `r3j_` fixtures.
    ("without_graph:tactic_proof", 1437),
];

fn pinned_binder_classes() -> BTreeMap<String, usize> {
    PINNED_BINDER_CLASSES
        .iter()
        .map(|(k, v)| (k.to_string(), *v))
        .collect()
}

#[test]
fn gg_oracle_binders_fault_lambda_binder_whole_range() {
    let (classes, violations) =
        with_fault(AnalysisFault::LambdaBinderWholeRange, oracle_binder_classes);
    assert!(
        !violations.is_empty() || classes != pinned_binder_classes(),
        "LambdaBinderWholeRange must break gg_oracle_binders"
    );
}

#[test]
fn gg_oracle_binders() {
    if crate::data_gate::absent() {
        return;
    }
    let (classes, violations) = oracle_binder_classes();
    assert!(
        violations.is_empty(),
        "gg_oracle_binders:\n{}",
        violations.join("\n")
    );
    let pinned: BTreeMap<String, usize> = PINNED_BINDER_CLASSES
        .iter()
        .map(|(k, v)| (k.to_string(), *v))
        .collect();
    assert_eq!(classes, pinned, "gg_oracle_binders: class counts");
}

/// Inline sources where OxiLean elaborates `if` and `match` on `Bool` (the fixtures' `if`s use
/// `≤`, which the prelude lacks, and their `match`es have several scrutinees).
const INLINE: &[&str] = &[
    "def pick (b : Bool) (x y : Nat) : Nat :=\n  if b then x else y\n",
    "def pick2 (b : Bool) (x y : Nat) : Nat :=\n  match b with\n  | true => x\n  | false => y\n",
    "def boolNot (b : Bool) : Bool :=\n  if b then false else true\n",
    "theorem hv (p : Prop) (hp : p) : p :=\n  have h : p := hp; h\n",
];

/// Checks one `if`/`match` at `range` (`is_if`) in `g`; returns whether it elaborated.
fn check_branch(
    what: &str,
    g: &BuiltDag,
    range: (usize, usize),
    is_if: bool,
    violations: &mut Vec<String>,
) -> Option<bool> {
    let dag = &g.dag;
    let Some(node) = dag.nodes.iter().find(|n| g.bytes[n.id] == range) else {
        violations.push(format!("{what}: no node at {range:?}"));
        return None;
    };
    let parts: Vec<_> = dag
        .edges
        .iter()
        .filter(|e| e.kind == FlowEdgeKind::Part && e.from == node.id)
        .collect();
    match &node.outcome {
        FlowOutcome::NotElaborated { cause, .. } => {
            if cause.is_empty() {
                violations.push(format!("{what}: not elaborated without a cause"));
            }
            if parts
                .iter()
                .any(|e| e.label == "then" || e.label == "else" || e.label.starts_with("| "))
            {
                violations.push(format!("{what}: a not-elaborated node has branch parts"));
            }
            Some(false)
        }
        FlowOutcome::Elaborated => {
            if node.kind != FlowNodeKind::Branch {
                violations.push(format!("{what}: kind {:?}", node.kind));
            }
            let (first, want) = if is_if {
                ("if", FlowNodeKind::Condition)
            } else {
                ("match", FlowNodeKind::MatchScrutinee)
            };
            match parts.first() {
                Some(e) if e.label == first && dag.nodes[e.to].kind == want => {}
                other => violations.push(format!(
                    "{what}: first part {:?}, want `{first}` to a {want:?}",
                    other.map(|e| (&e.label, dag.nodes[e.to].kind))
                )),
            }
            let rest: Vec<&str> = parts.iter().skip(1).map(|e| e.label.as_str()).collect();
            let ok = if is_if {
                rest == ["then", "else"]
            } else {
                !rest.is_empty()
                    && rest
                        .iter()
                        .all(|l| l.starts_with("| ") && l.ends_with("=>"))
            };
            if !ok {
                violations.push(format!("{what}: branch parts {rest:?}"));
            }
            Some(true)
        }
        other => {
            violations.push(format!("{what}: outcome {other:?}"));
            None
        }
    }
}

fn if_match_counts() -> (BTreeMap<String, usize>, Vec<String>) {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut violations = Vec::new();
    for name in fixture_names() {
        let file = elab(&source(&name));
        let mut graphs = FlowGraphs::new();
        for s in records(&name, "scope") {
            let is_if = s["kind"] == "termIfThenElse";
            if !(is_if || s["kind"] == "Lean.Parser.Term.match") || s["in_tactic"] == true {
                continue;
            }
            let range = byte_range(&s);
            let key = match body_graph(&file, &mut graphs, range.0) {
                Err(why) => why.split(' ').next().unwrap_or_default().to_string(),
                Ok(g) => {
                    let what = format!("{name} {} {range:?}", if is_if { "if" } else { "match" });
                    match check_branch(&what, &g, range, is_if, &mut violations) {
                        Some(true) => "elaborated".to_string(),
                        Some(false) => "not_elaborated".to_string(),
                        None => "violation".to_string(),
                    }
                }
            };
            *counts.entry(format!("fixtures {key}")).or_default() += 1;
        }
    }
    for src in INLINE {
        let file = elab(src);
        let mut graphs = FlowGraphs::new();
        for (kw, is_if) in [("if ", true), ("match ", false)] {
            for (at, _) in src.match_indices(kw) {
                let Ok(g) = body_graph(&file, &mut graphs, at) else {
                    violations.push(format!("inline: no graph at {at}"));
                    continue;
                };
                let range = (at, src.trim_end().len());
                let what = format!("inline {kw}at {at}");
                let key = match check_branch(&what, &g, range, is_if, &mut violations) {
                    Some(true) => "elaborated",
                    Some(false) => "not_elaborated",
                    None => "violation",
                };
                *counts.entry(format!("inline {key}")).or_default() += 1;
            }
        }
    }
    (counts, violations)
}

/// The pinned `if`/`match` outcomes of `gg_if_match_structure`.
const PINNED_IF_MATCH: &[(&str, usize)] = &[
    // s15 `describe`'s `match`: OxiLean's parser read no declaration there.
    ("fixtures no_declaration", 1),
    // Round 3 (`tui-r3-fix2`): `r3f_scopes_nested` `g`, `r3f_scopes_parse_error` `oops` (literal
    // and wildcard patterns; the declaration is the named outcome "this `match`", the graph
    // still holds its alternatives).
    // `tui-r3-fix4`: + 1, `r3i_let_fun` `c9` (`if b then 1 else 0`).
    ("fixtures elaborated", 3),
    // s02 `or_comm_match` (pattern variables), s18 `maxOf` (`≤`), `bothZero`, `addPairs`
    // (several scrutinees); v11's `match` (pattern variables) and `if` (`≤`). Each is a
    // non-tactic `termIfThenElse` / `match` scope of Lean's records (re-measured 2026-12-06).
    // `tui-r3-fix4`: + 1, `r3i_pairs`' `match p with` (pattern variables).
    ("fixtures not_elaborated", 7),
    ("inline elaborated", 3),
];

#[test]
fn gg_if_match_structure() {
    if crate::data_gate::absent() {
        return;
    }
    let (counts, violations) = if_match_counts();
    assert!(
        violations.is_empty(),
        "gg_if_match_structure:\n{}",
        violations.join("\n")
    );
    let pinned: BTreeMap<String, usize> = PINNED_IF_MATCH
        .iter()
        .map(|(k, v)| (k.to_string(), *v))
        .collect();
    assert_eq!(counts, pinned, "gg_if_match_structure: counts");
}

#[test]
fn gg_if_match_structure_fault_else_on_condition() {
    let (_, violations) = with_fault(AnalysisFault::ElseOnCondition, if_match_counts);
    assert!(
        !violations.is_empty(),
        "ElseOnCondition must break gg_if_match_structure"
    );
}

fn strip_dagger(name: &str) -> &str {
    name.trim_end_matches('✝')
}

/// The names of the binders written inside declaration `index` (every binder record in its
/// range), so that a name from a sibling scope is caught even where the graph has no node for
/// its binder.
fn declared_binders(file: &FileElab, index: usize) -> Vec<String> {
    let Some(terms) = oxilean_elab::frontend::decl_terms(file, index) else {
        return Vec::new();
    };
    let records = oxilean_infoview::flow::records::Records::new(terms.tree);
    records
        .binders
        .iter()
        .map(|b| b.data.name.to_string())
        .collect()
}

fn scope_violations() -> Vec<String> {
    let mut out = Vec::new();
    let mut sources: Vec<(String, String)> = fixture_names()
        .into_iter()
        .map(|n| {
            let s = source(&n);
            (n, s)
        })
        .collect();
    sources.extend(INLINE.iter().map(|s| ("inline".to_string(), s.to_string())));
    for (name, src) in sources {
        let file = elab(&src);
        let mut graphs = FlowGraphs::new();
        for i in 0..file.decls.len() {
            let Some(BodyFlow::Graph(g)) = graphs.decl(&file, i).map(|f| f.body.clone()) else {
                continue;
            };
            let dag = &g.dag;
            let params: HashSet<String> = dag
                .nodes
                .iter()
                .filter(|n| n.parent.is_none() && n.kind == FlowNodeKind::Binding)
                .filter_map(|n| n.binder.as_ref().map(|b| b.name.clone()))
                .collect();
            // Names bound somewhere in the graph or the declaration (a name bound nowhere in it,
            // such as a section `variable`, is visible from outside the declaration).
            let bound_inside: HashSet<String> = dag
                .nodes
                .iter()
                .flat_map(|n| {
                    n.binder.iter().map(|b| b.name.clone()).chain(
                        n.bindings
                            .iter()
                            .filter(|b| b.introduced)
                            .map(|b| b.name.clone()),
                    )
                })
                .chain(declared_binders(&file, i))
                .collect();
            for node in &dag.nodes {
                let mut bound: HashSet<String> = params.clone();
                let mut at = Some(node.id);
                while let Some(k) = at {
                    let n = &dag.nodes[k];
                    bound.extend(n.binder.iter().map(|b| b.name.clone()));
                    bound.extend(
                        n.bindings
                            .iter()
                            .filter(|b| b.introduced)
                            .map(|b| b.name.clone()),
                    );
                    at = n.parent;
                }
                for v in &node.bindings {
                    let local = strip_dagger(&v.name);
                    if bound_inside.contains(local) && !bound.contains(local) {
                        out.push(format!(
                            "{name} {:?} node {} `{}`: `{}` is visible but bound by no enclosing node",
                            file.decls[i].name, node.id, node.text, v.name
                        ));
                    }
                }
            }
        }
    }
    out
}

#[test]
fn gg_visible_scope() {
    if crate::data_gate::absent() {
        return;
    }
    let violations = scope_violations();
    assert!(
        violations.is_empty(),
        "gg_visible_scope:\n{}",
        violations.join("\n")
    );
}

#[test]
fn gg_visible_scope_fault_sibling_scope() {
    let violations = with_fault(AnalysisFault::SiblingScopeVisible, scope_violations);
    assert!(
        !violations.is_empty(),
        "SiblingScopeVisible must break gg_visible_scope"
    );
}

/// A graph as text: one line per node, then one per edge.
fn render(dag: &DataFlowDag) -> String {
    let mut out = String::new();
    for n in &dag.nodes {
        let kind = serde_json::to_value(n.kind)
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default();
        let outcome = match &n.outcome {
            FlowOutcome::Elaborated => "ok".to_string(),
            FlowOutcome::NotElaborated { form, cause } => {
                format!("not elaborated ({form}: {cause})")
            }
            other => format!("{other:?}"),
        };
        let binder = n
            .binder
            .as_ref()
            .map(|b| {
                format!(
                    " binds {} : {}",
                    b.name,
                    b.ty.clone().unwrap_or_else(|| "?".into())
                )
            })
            .unwrap_or_default();
        let ty = n
            .expected
            .as_ref()
            .or(n.ty.as_ref())
            .map(|t| format!(" : {t}"))
            .unwrap_or_default();
        out.push_str(&format!(
            "#{} {kind} `{}`{ty}{binder} [{outcome}{}]\n",
            n.id,
            n.text.split_whitespace().collect::<Vec<_>>().join(" "),
            if n.is_complete { ", complete" } else { "" }
        ));
    }
    for e in &dag.edges {
        match e.kind {
            FlowEdgeKind::Part => {
                out.push_str(&format!("{} -> {} part `{}`\n", e.from, e.to, e.label))
            }
            _ => out.push_str(&format!(
                "{} -> {} use `{}` x{}\n",
                e.from, e.to, e.label, e.uses
            )),
        }
    }
    out
}

fn graph_of(src: &str, decl: &str) -> DataFlowDag {
    let file = elab(src);
    let mut graphs = FlowGraphs::new();
    let index = file
        .decls
        .iter()
        .position(|d| d.name.as_deref() == Some(decl))
        .unwrap_or_else(|| panic!("no declaration {decl}"));
    match graphs.decl(&file, index).map(|f| &f.body) {
        Some(BodyFlow::Graph(g)) => g.dag.clone(),
        other => panic!("{decl}: no graph: {other:?}"),
    }
}

const GOLDEN_COMPOSE: &str = "\
#0 binding `f` : Nat → Nat binds f : Nat → Nat [ok, complete]
#1 binding `g` : Nat → Nat binds g : Nat → Nat [ok, complete]
#2 lambda `fun x => (fun y => f y) (g x)` : Nat → Nat binds x : Nat [ok, complete]
#3 result `(fun y => f y) (g x)` : Nat [ok, complete]
#4 lambda `fun y => f y` binds y : Nat [ok, complete]
#5 other `f y` : Nat [ok, complete]
2 -> 3 part `body`
3 -> 4 part `fn`
4 -> 5 part `body`
0 -> 5 use `f` x1
1 -> 3 use `g` x1
2 -> 3 use `x` x1
4 -> 5 use `y` x1
";

const GOLDEN_TWICE: &str = "\
#0 binding `f` : Nat → Nat binds f : Nat → Nat [ok, complete]
#1 lambda `fun x => f (f x)` : Nat → Nat binds x : Nat [ok, complete]
#2 result `f (f x)` : Nat [ok, complete]
1 -> 2 part `body`
0 -> 2 use `f` x2
1 -> 2 use `x` x1
";

const GOLDEN_PICK: &str = "\
#0 binding `b` : Bool binds b : Bool [ok, complete]
#1 binding `x` : Nat binds x : Nat [ok, complete]
#2 binding `y` : Nat binds y : Nat [ok, complete]
#3 branch `if b then x else y` : Nat [ok]
#4 condition `b` : Bool [ok, complete]
#5 result `x` : Nat [ok, complete]
#6 result `y` : Nat [ok, complete]
3 -> 4 part `if`
3 -> 5 part `then`
3 -> 6 part `else`
0 -> 4 use `b` x1
1 -> 5 use `x` x1
2 -> 6 use `y` x1
";

fn golden_mismatches() -> Vec<String> {
    let cases = [
        (
            "s18 compose",
            graph_of(&source("s18_term_forms"), "compose"),
            GOLDEN_COMPOSE,
        ),
        (
            "s01 twice",
            graph_of(&source("s01_term_fun"), "twice"),
            GOLDEN_TWICE,
        ),
        ("inline pick", graph_of(INLINE[0], "pick"), GOLDEN_PICK),
    ];
    cases
        .into_iter()
        .filter_map(|(what, dag, want)| {
            let got = render(&dag);
            (got != want).then(|| format!("{what}:\n--- got\n{got}--- want\n{want}"))
        })
        .collect()
}

#[test]
fn gg_hand_goldens() {
    if crate::data_gate::absent() {
        return;
    }
    let bad = golden_mismatches();
    assert!(bad.is_empty(), "gg_hand_goldens:\n{}", bad.join("\n"));
}

#[test]
fn gg_hand_goldens_fault_else_on_condition() {
    let bad = with_fault(AnalysisFault::ElseOnCondition, golden_mismatches);
    assert!(
        !bad.is_empty(),
        "ElseOnCondition must break gg_hand_goldens"
    );
}

/// The byte of the `n`-th (0-based) occurrence of `needle` in `src`, plus `offset`.
fn at(src: &str, needle: &str, n: usize, offset: usize) -> usize {
    src.match_indices(needle)
        .nth(n)
        .map(|(i, _)| i + offset)
        .unwrap_or_else(|| panic!("`{needle}` #{n} not found"))
}

fn current_text(src: &str, position: Position) -> Option<String> {
    let file = elab(src);
    let snap = oxilean_infoview::snapshot_cached(&file, position, true, &mut FlowGraphs::new());
    match snap.block.map(|b| b.data_flow) {
        Some(DataFlowSlot::Present { dag, current }) => current.node.map(|i| {
            dag.nodes[i]
                .text
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        }),
        other => Some(format!("slot {other:?}")),
    }
}

/// The current node at chosen positions, as violations.
fn current_node_violations() -> Vec<String> {
    let mut out = Vec::new();
    let mut expect = |what: &str, got: Option<String>, want: &str| {
        if got.as_deref() != Some(want) {
            out.push(format!("{what}: current {got:?}, want {want:?}"));
        }
    };
    let s18 = source("s18_term_forms");
    // Line `theorem id_fun (α : Type) (x : α) : …`: `x` after `α` (two bytes, one UTF-16
    // unit): the column is in UTF-16 units.
    let line = s18[..at(&s18, "theorem id_fun", 0, 0)]
        .matches('\n')
        .count() as u32;
    let line_text = s18.lines().nth(line as usize).unwrap_or_default();
    let col_x = line_text[..line_text.find("(x").unwrap_or(0) + 1]
        .encode_utf16()
        .count() as u32;
    expect(
        "x on the α line",
        current_text(&s18, Position::lsp(line, col_x)),
        "x",
    );
    let col_alpha = line_text[..line_text.find('α').unwrap_or(0)]
        .encode_utf16()
        .count() as u32;
    expect("α", current_text(&s18, Position::lsp(line, col_alpha)), "α");
    let file = elab(&s18);
    let mut graphs = FlowGraphs::new();
    let current = |graphs: &mut FlowGraphs, file: &FileElab, byte: usize| match slots_at(
        file, graphs, byte,
    )
    .0
    {
        DataFlowSlot::Present { dag, current } => Some(
            current
                .node
                .map(|i| format!("{:?} {}", dag.nodes[i].kind, dag.nodes[i].text))
                .unwrap_or_else(|| "none".to_string()),
        ),
        other => Some(format!("slot {other:?}")),
    };
    // Between the two parameters of `compose`: no node.
    let between = at(&s18, "(f : Nat → Nat) (g", 0, "(f : Nat → Nat)".len());
    expect(
        "between two parameters",
        current(&mut graphs, &file, between),
        "none",
    );
    // Inside the inner lambda's body of `compose`: `f y`.
    expect(
        "lambda body",
        current(&mut graphs, &file, at(&s18, "f y)", 0, 0)),
        "Other f y",
    );
    // Between a `have` and its body (on the space after `;`): the `have` binding.
    let hv = INLINE[3];
    let file = elab(hv);
    let mut graphs = FlowGraphs::new();
    expect(
        "between a have and its body",
        current(&mut graphs, &file, at(hv, "; h", 0, 1)),
        "Binding have h : p := hp; h",
    );
    out
}

#[test]
fn gh_current_node() {
    if crate::data_gate::absent() {
        return;
    }
    let v = current_node_violations();
    assert!(v.is_empty(), "gh_current_node:\n{}", v.join("\n"));
}

#[test]
fn gh_current_node_fault_outermost() {
    let v = with_fault(AnalysisFault::OutermostFlowNode, current_node_violations);
    assert!(
        !v.is_empty(),
        "OutermostFlowNode must break gh_current_node"
    );
}

/// The effect-slot and data-slot states at chosen places, as violations.
fn effect_violations() -> Vec<String> {
    let mut out = Vec::new();
    let mut check = |what: &str,
                     src: &str,
                     byte: usize,
                     effect: &dyn Fn(&EffectFlowSlot) -> bool,
                     data: &dyn Fn(&DataFlowSlot) -> bool| {
        let file = elab(src);
        let (d, e) = slots_at(&file, &mut FlowGraphs::new(), byte);
        if !effect(&e) {
            out.push(format!("{what}: effect slot {e:?}"));
        }
        if !data(&d) {
            out.push(format!("{what}: data slot {d:?}"));
        }
    };
    let do_unsupported = |e: &EffectFlowSlot| matches!(e, EffectFlowSlot::Unsupported { construct, cause: UnsupportedCause::DoNotElaborated, .. } if construct == "do");
    let no_do = |e: &EffectFlowSlot| {
        matches!(
            e,
            EffectFlowSlot::NotApplicable {
                reason: NotApplicableReason::NoDoBlock
            }
        )
    };
    let s13 = source("s13_do_io");
    // `safeDiv`'s block (its `if b == 0 then … else …` with `do` branches, read since S2-02 by
    // Lean's layout): a `do` block OxiLean does not elaborate.
    check(
        "s13 safeDiv do",
        &s13,
        at(&s13, "  if b == 0", 0, 3),
        &do_unsupported,
        &|d| {
            matches!(
                d,
                DataFlowSlot::Unsupported {
                    cause: UnsupportedCause::NotReachedByElaborator,
                    ..
                }
            )
        },
    );
    let s14 = source("s14_do_state");
    let s14_do = {
        let file = elab(&s14);
        let mut graphs = FlowGraphs::new();
        (0..file.decls.len())
            .filter_map(|i| {
                graphs
                    .decl(&file, i)
                    .and_then(|f| f.do_blocks.first().copied())
            })
            .next()
    };
    match s14_do {
        Some((s, e)) => check("s14 do", &s14, (s + e) / 2, &do_unsupported, &|_| true),
        None => check("s14: no do block parsed", "", 0, &|_| false, &|_| true),
    }
    let s01 = source("s01_term_fun");
    check(
        "s01 term proof",
        &s01,
        at(&s01, "fun x => f (f x)", 0, 9),
        &no_do,
        &|d| matches!(d, DataFlowSlot::Present { .. }),
    );
    let s03 = source("s03_intro_exact_apply");
    check(
        "s03 tactic proof",
        &s03,
        at(&s03, "intro hpq", 0, 1),
        &no_do,
        &|d| {
            matches!(
                d,
                DataFlowSlot::NotApplicable {
                    reason: NotApplicableReason::TacticProof
                }
            )
        },
    );
    // v12 (GK-B08): the ends of the last lines of a `do` block (a `match` arm's `pure 0`, the
    // nested block's `pure (a * 2)`), 1-based line:column as the TUI's status line shows them.
    let v12 = source("v12_do_code");
    for (line, col) in [(24usize, 19usize), (45, 14)] {
        let byte = v12
            .split_inclusive('\n')
            .take(line - 1)
            .map(str::len)
            .sum::<usize>()
            + v12
                .lines()
                .nth(line - 1)
                .map_or(0, |l| l.chars().take(col - 1).map(char::len_utf8).sum());
        check(
            &format!("v12 {line}:{col}"),
            &v12,
            byte,
            &do_unsupported,
            &|_| true,
        );
    }
    // Every byte of every `do` term in real Lean's records (`*.terms.jsonl`, scope kind
    // `Lean.Parser.Term.do`, end included) of v12, s13, s14: the slot never says "no `do`
    // block" (it may say the command did not parse).
    let mut lean_do = Vec::new();
    for name in ["v12_do_code", "s13_do_io", "s14_do_state"] {
        let src = source(name);
        let file = elab(&src);
        let mut graphs = FlowGraphs::new();
        let records =
            std::fs::read_to_string(common::fixtures_dir().join(format!("{name}.terms.jsonl")))
                .unwrap_or_default();
        let mut scopes = 0;
        for line in records.lines() {
            let Ok(v) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            if v["rec"] != "scope" || v["kind"] != "Lean.Parser.Term.do" {
                continue;
            }
            scopes += 1;
            let r = &v["range"]["byte"];
            let (a, b) = (
                r[0].as_u64().unwrap_or(0) as usize,
                r[1].as_u64().unwrap_or(0) as usize,
            );
            for byte in a..=b {
                let (_, e) = slots_at(&file, &mut graphs, byte);
                if no_do(&e) {
                    lean_do.push(format!(
                        "{name}: byte {byte} in Lean's do term {a}..{b}: no do block"
                    ));
                }
            }
        }
        if scopes == 0 {
            lean_do.push(format!("{name}: no do term in Lean's records"));
        }
    }
    let unparsed = |e: &EffectFlowSlot| matches!(e, EffectFlowSlot::Unsupported { cause: UnsupportedCause::CommandNotParsed, message: Some(m), .. } if m.contains("parse error"));
    // `main` (its `IO.println s!"…"`: the `s!` OxiLean's parser does not read) is not parsed.
    check(
        "s13 unparsed command",
        &s13,
        at(&s13, "let s ←", 0, 4),
        &unparsed,
        &|d| {
            matches!(
                d,
                DataFlowSlot::Unsupported {
                    cause: UnsupportedCause::CommandNotParsed,
                    ..
                }
            )
        },
    );
    out.extend(lean_do);
    out
}

#[test]
fn gh_effect_slot_positions() {
    if crate::data_gate::absent() {
        return;
    }
    let v = effect_violations();
    assert!(v.is_empty(), "gh_effect_slot_positions:\n{}", v.join("\n"));
}

#[test]
fn gh_effect_slot_positions_fault_do_not_applicable() {
    let v = with_fault(AnalysisFault::DoNotApplicable, effect_violations);
    assert!(
        !v.is_empty(),
        "DoNotApplicable must break gh_effect_slot_positions"
    );
}

/// Builds over 200 cursor moves through s18, then after one change.
fn session_builds() -> (usize, usize, usize) {
    let src = source("s18_term_forms");
    let mut session = FileSession::from_source(
        "file:///s18.lean",
        src.clone(),
        SessionOptions {
            frontend: {
                let mut options = FrontendOptions::default();
                options.timing = false;
                options.term_info = true;
                options
            },
            ..SessionOptions::default()
        },
    );
    let lines = src.lines().count() as u32;
    for k in 0..200u32 {
        let _ = session.snapshot(Position::lsp(k % lines, (k * 7) % 30));
    }
    let first = session.flow_builds();
    session.set_source(format!("{src}\n-- changed\n"));
    for k in 0..50u32 {
        let _ = session.snapshot(Position::lsp(k % lines, (k * 3) % 30));
    }
    (first, session.flow_builds(), session.file().decls.len())
}

#[test]
fn df_built_once_per_declaration() {
    if crate::data_gate::absent() {
        return;
    }
    let (first, after, decls) = session_builds();
    assert!(
        first <= decls,
        "df_built_once_per_declaration: {first} builds for {decls} declarations"
    );
    assert!(
        after - first <= decls,
        "df_built_once_per_declaration: {} builds after the change",
        after - first
    );
}

#[test]
fn df_built_once_fault_cache_bypass() {
    let (first, _, decls) = with_fault(AnalysisFault::FlowCacheBypass, session_builds);
    assert!(
        first > decls,
        "FlowCacheBypass must break df_built_once_per_declaration"
    );
}

/// The elaborated headers of s18 `compose` and s01 `exists_succ`, as violations.
fn signature_violations() -> Vec<String> {
    let mut out = Vec::new();
    let header = |src: &str, needle: &str| {
        let file = elab(src);
        let byte = at(src, needle, 0, 4);
        let snap = oxilean_infoview::snapshot_cached(
            &file,
            oxilean_infoview::convert::position(&file.positions, byte),
            true,
            &mut FlowGraphs::new(),
        );
        serde_json::to_value(snap.block.map(|b| b.signature)).unwrap_or_default()
    };
    let json = header(&source("s18_term_forms"), "def compose");
    let e = &json["elaborated"];
    if !(e["state"] == "elaborated"
        && e["binders"][0]["name"] == "f"
        && e["binders"][0]["type"] == "Nat → Nat"
        && e["binders"][1]["name"] == "g"
        && e["type"] == "Nat → Nat")
    {
        out.push(format!("compose: {json}"));
    }
    // A header the elaborator stopped in (`+` is unknown): named, with the cause.
    let json = header(&source("s01_term_fun"), "theorem exists_succ");
    let e = &json["elaborated"];
    if !(e["state"] == "not_elaborated" && e["cause"].as_str().is_some_and(|c| c.contains('+'))) {
        out.push(format!("exists_succ: {json}"));
    }
    out
}

#[test]
fn signature_elaborated_beside_source() {
    if crate::data_gate::absent() {
        return;
    }
    let v = signature_violations();
    assert!(v.is_empty(), "signature:\n{}", v.join("\n"));
}

#[test]
fn signature_fault_ignores_stops() {
    let v = with_fault(AnalysisFault::SignatureIgnoresStops, signature_violations);
    assert!(
        !v.is_empty(),
        "SignatureIgnoresStops must break the signature check"
    );
}

/// Every named outcome of the fixtures where OxiLean's elaborator stopped: `not_elaborated`
/// nodes by (form, cause), and bodies the elaborator did not reach by their first error.
fn named_outcomes() -> BTreeMap<String, usize> {
    let mut out: BTreeMap<String, usize> = BTreeMap::new();
    for name in fixture_names() {
        let file = elab(&source(&name));
        let mut graphs = FlowGraphs::new();
        for i in 0..file.decls.len() {
            let Some(flows) = graphs.decl(&file, i).cloned() else {
                continue;
            };
            if let BodyFlow::NotReached(m) = &flows.body {
                *out.entry(format!("body not reached: {m}")).or_default() += 1;
            }
            let dags = match &flows.body {
                BodyFlow::Graph(g) => vec![g.dag.clone()],
                _ => Vec::new(),
            }
            .into_iter()
            .chain(
                flows
                    .tactic_terms
                    .iter()
                    .filter_map(|t| t.graph.as_ref().map(|g| g.dag.clone())),
            );
            for dag in dags {
                for n in &dag.nodes {
                    if let FlowOutcome::NotElaborated { form, cause } = &n.outcome {
                        *out.entry(format!("node {form}: {cause}")).or_default() += 1;
                    }
                }
            }
        }
    }
    out
}

/// The pinned named outcomes over every fixture family (re-measured 2026-12-06: the `s` part has
/// the earlier pin's counts, with the texts of the named causes that replaced the raw
/// `NameNotFound` errors; the `gk`, `p` and `v` parts were not pinned before).
/// Round 3e (`tui-r3-fix1`): the causes carry the presentation of the verdict module (decision
/// D4): a limit opens with "not elaborated: ", and a certified user error is Lean's own text
/// without OxiLean's note (`Unknown identifier `foo_unknown``). Measured without the `r3e_`
/// fixtures, every count of the earlier fixtures is the earlier pin's, except the two
/// certified mismatches of `exact Or.inl hq` inside `first` (R3-E4).
const PINNED_NAMED_OUTCOMES: &[(&str, usize)] = &[
    // Round 3e (`tui-r3-fix1`): `r3e_duplicate_name`, Lean's error of a name declared again (the
    // body is not reached, as in Lean).
    ("body not reached: `N.b` has already been declared", 1),
    ("body not reached: `a` has already been declared", 1),
    ("body not reached: `c` has already been declared", 1),
    ("body not reached: `t1` has already been declared", 1),
    // Round 3 (`tui-r3-fix2`, D3): structures, inductives and instances are named outcomes.
    ("body not reached: not elaborated: OxiLean does not elaborate `instance` declarations yet (it would have to check that `Inhabited` is a class and register the instance; OxiLean has no type classes). Lean may accept this declaration.", 3),
    // The elaborator stopped before the body (`s` 9, `v` 9).
    ("body not reached: not elaborated: OxiLean does not elaborate auto-bound implicit arguments yet: Lean binds the unknown name `β` of the declaration's header as an implicit argument (`autoImplicit`)", 1),
    // Fixer round 3 (`tui-r3-parse2`): `r3_scope_errors` `Geo.app_nil'`.
    ("body not reached: not elaborated: OxiLean does not elaborate the notation `++` yet: Lean elaborates it as `HAppend.hAppend`, through a type class, and OxiLean's prelude has neither that class nor instance resolution", 1),
    // Fixer round 3 (`tui-r3-parse2`): + 3 (`r3_attribute_command` `t1`, `t2`, `Q.q_add`).
    ("body not reached: not elaborated: OxiLean does not elaborate the notation `+` yet: Lean elaborates it as `HAdd.hAdd`, through a type class, and OxiLean's prelude has neither that class nor instance resolution", 6),
    // Round 3 (`tui-r3-fix3`): + 1, `r3g_decl_heads`.
    ("body not reached: not elaborated: OxiLean does not elaborate the notation `≤` yet: Lean elaborates it as `LE.le`, through a type class, and OxiLean's prelude has neither that class nor instance resolution", 3),
    // `tui-r3-parse3`: S2-02: `v12_do_code exceptDo` is read whole (its `do` by Lean's layout).
    ("body not reached: not elaborated: `Except` is a constant of Lean's library, which OxiLean does not load (it has its own prelude only): OxiLean does not elaborate what uses it yet", 1),
    // `tui-r3-parse3`: 6 -> 9: + 1 from the `do` blocks of `s13_do_io` / `v12_do_code` read whole
    // since S2-02 (net of `main`, now not parsed for its `s!`); + 2, `r3h_do_layout` `tryCatch`,
    // `noValue`.
    ("body not reached: not elaborated: `IO` is a constant of Lean's library, which OxiLean does not load (it has its own prelude only): OxiLean does not elaborate what uses it yet", 9),
    // Round 3 (`tui-r3-fix3`): `r3g_unknown_names` (`List.reverse` is not in OxiLean's prelude).
    ("body not reached: not elaborated: `List.reverse` is a constant of Lean's library, which OxiLean does not load (it has its own prelude only): OxiLean does not elaborate what uses it yet", 1),
    // Round 3e (`tui-r3-fix1`): 1 from the earlier fixtures (pin 1), 2 from the `r3e_` fixtures.
    // `tui-r3-parse3`: 2 -> 6, `r3h_do_layout` (S2-02): `unwrap`, `addOpt`, `deeper`, `letElse`.
    ("body not reached: not elaborated: `Option` is a constant of Lean's library, which OxiLean does not load (it has its own prelude only): OxiLean does not elaborate what uses it yet", 6),
    // Fixer round 3 (`tui-r3-parse`): `Σ`/`Σ'` binder notations of `r3_binder_notations`.
    ("body not reached: not elaborated: `PSigma` is a constant of Lean's library, which OxiLean does not load (it has its own prelude only): OxiLean does not elaborate what uses it yet", 1),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    ("body not reached: not elaborated: `ReaderT` is a constant of Lean's library, which OxiLean does not load (it has its own prelude only): OxiLean does not elaborate what uses it yet", 2),
    // `tui-r3-fix4`: 2 -> 3, `r3i_pairs` `sig`.
    ("body not reached: not elaborated: `Sigma` is a constant of Lean's library, which OxiLean does not load (it has its own prelude only): OxiLean does not elaborate what uses it yet", 3),
    // `tui-r3-parse3`: S2-02: a `do` declaration of `s14_do_state` read whole, whose `StateM` is the
    // first library constant met.
    ("body not reached: not elaborated: `StateM` is a constant of Lean's library, which OxiLean does not load (it has its own prelude only): OxiLean does not elaborate what uses it yet", 1),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    // `StateT` (1, `s14_do_state labelled`): gone since S2-02; its block is read by Lean's layout
    // up to its `s!`, which OxiLean's parser does not read (a named parse error, no body).
    ("body not reached: not elaborated: `id` is a constant of Lean's library, which OxiLean does not load (it has its own prelude only): OxiLean does not elaborate what uses it yet", 1),
    // Fixer round 3 (`tui-r3-parse2`): uses of declarations OxiLean did not elaborate
    // (`r3_unread_commands` `color_refl`, `r3_variable_commands`' first `example`, and
    // `s16_structures` `Point.origin`, a command again since the scopes are flat).
    ("body not reached: not elaborated: uses `Color` (line 15), which OxiLean did not elaborate", 1),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    ("body not reached: not elaborated: uses `Light` (line 31), which OxiLean did not elaborate", 3),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    ("body not reached: not elaborated: uses `Marked` (line 53), which OxiLean did not elaborate", 2),
    // Round 3 (`tui-r3-fix2`, D3): structures, inductives and instances are named outcomes.
    ("body not reached: not elaborated: uses `Opts` (line 38), which OxiLean did not elaborate", 1),
    // Round 3 (`tui-r3-fix2`, D3): structures, inductives and instances are named outcomes.
    ("body not reached: not elaborated: uses `Pair2` (line 41), which OxiLean did not elaborate", 2),
    // Round 3 (`tui-r3-fix2`, D3): structures, inductives and instances are named outcomes.
    ("body not reached: not elaborated: uses `Pair` (line 23), which OxiLean did not elaborate", 1),
    ("body not reached: not elaborated: uses `Point` (line 3), which OxiLean did not elaborate", 1),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    ("body not reached: not elaborated: uses `Sized` (line 44), which OxiLean did not elaborate", 1),
    // Round 3 (`tui-r3-fix2`, D3): structures, inductives and instances are named outcomes.
    ("body not reached: not elaborated: uses `Span` (line 1), which OxiLean did not elaborate", 6),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    ("body not reached: not elaborated: uses `Tagged` (line 19), which OxiLean did not elaborate", 2),
    // Round 3 (`tui-r3-fix2`, D3): structures, inductives and instances are named outcomes.
    ("body not reached: not elaborated: uses `Tone` (line 28), which OxiLean did not elaborate", 3),
    // Round 3 (`tui-r3-fix2`, D3): structures, inductives and instances are named outcomes.
    ("body not reached: not elaborated: uses `Wide` (line 33), which OxiLean did not elaborate", 1),
    // Round 3 (`tui-r3-fix2`, D3): structures, inductives and instances are named outcomes.
    ("body not reached: not elaborated: uses `Witness` (line 27), which OxiLean did not elaborate", 1),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    // Round 3 (`tui-r3-fix2`, step 6): + 1, `p0_1` (the sorry copied from the recovered `p0`).
    ("body not reached: not elaborated: uses `p0` (line 45), which OxiLean did not elaborate", 2),
    ("body not reached: not elaborated: uses `α` (line 1), which OxiLean did not elaborate", 1),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    ("node anonymous constructor: Application type mismatch: The argument\n  hr\nhas type\n  r\nbut is expected to have type\n  q\nin the application\n  ⟨hp, hr⟩", 1),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    ("node anonymous constructor: Application type mismatch: The last\n  hp\nargument has type\n  p\nbut is expected to have type\n  q\nin the application\n  ⟨hp, hp⟩", 1),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    ("node anonymous constructor: Unknown identifier `hpp`", 1),
    // Round 3 (`tui-r3-fix3`): `r3g_unknown_names`, Lean's error there.
    ("node anonymous constructor: Unknown identifier `hqq`", 1),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    ("node app: Application type mismatch: The argument\n  hb\nhas type\n  P b\nbut is expected to have type\n  P a\nin the application\n  Exists.intro a hb", 1),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    ("node app: Application type mismatch: The argument\n  hq\nhas type\n  q\nbut is expected to have type\n  p\nin the application\n  (fun h => h) hq", 1),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    ("node app: Application type mismatch: The argument\n  hq\nhas type\n  q\nbut is expected to have type\n  p\nin the application\n  And.intro hq", 2),
    // Round 3e (`tui-r3-fix1`, R3-E4): Lean's certified error there (`s08` / `v03` `exact Or.inl hq`
    // inside `first`); before, the mismatch was not certified. 2 of the earlier fixtures.
    ("node app: Application type mismatch: The argument\n  hq\nhas type\n  q\nbut is expected to have type\n  p\nin the application\n  Or.inl hq", 2),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    ("node app: Application type mismatch: The argument\n  hq\nhas type\n  q\nbut is expected to have type\n  p\nin the application\n  f hq", 2),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    ("node app: Application type mismatch: The last\n  f\nargument has type\n  p → q\nbut is expected to have type\n  q → p\nin the application\n  { mp := f, mpr := f }", 1),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    ("node app: Application type mismatch: The last\n  f\nargument has type\n  p → q\nbut is expected to have type\n  q → q\nin the application\n  Or.elim h f f", 1),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    ("node app: Application type mismatch: The last\n  hp\nargument has type\n  p\nbut is expected to have type\n  q\nin the application\n  ⟨hp, hp⟩", 1),
    // Nodes where the elaborator stopped. The `Unknown …` and `Invalid field` texts are Lean's own
    // errors at the same term (its `msg` records of `gk`/`p`). Since fixer round 3 the `where`
    // clause of `v11 area` stops the declaration (Lean's grammar continues it there), so the
    // unknown `go` is gone.
    // `tui-r3-parse3`: 4 -> 5, `r3h_where_fields` (S2-02): the application `y + x` of `f`.
    ("node app: OxiLean does not elaborate the notation `+` yet: Lean elaborates it as `HAdd.hAdd`, through a type class, and OxiLean's prelude has neither that class nor instance resolution", 5),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    // `tui-r3-fix4` (S2-01): the 2 `intro` of `r3e_d1a_blame_valid` resolve through the
    // `export` aliases and namespaces as in Lean; the outcome is gone.
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    ("node app: Unknown constant `And.lefft`", 1),
    ("node app: Unknown constant `Nat.bar_baz`", 1),
    // Round 3 (`tui-r3-fix3`): `r3g_unknown_names`, Lean's error there.
    ("node app: Unknown constant `Nat.le_refl_typo`", 1),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    ("node app: Unknown constant `Nat.succ_refl_missing`", 1),
    // Round 3 (`tui-r3-fix3`): `r3g_unknown_names`, Lean's error there.
    ("node app: Unknown constant `Nat.sux`", 1),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    ("node app: Unknown identifier `inll`", 1),
    // Round 3 (`tui-r3-fix3`): `r3g_unknown_names`, Lean's error there.
    ("node app: Unknown identifier `myHelper`", 1),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    ("node app: `And.casesOn` is a name Lean generates for a declaration of its library (or reserves for it), which OxiLean does not load: OxiLean does not elaborate what uses it yet", 1),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    ("node app: `Classical.byContradiction` is a constant of Lean's library, which OxiLean does not load (it has its own prelude only): OxiLean does not elaborate what uses it yet", 1),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    ("node app: `Eq.mp` is a constant of Lean's library, which OxiLean does not load (it has its own prelude only): OxiLean does not elaborate what uses it yet", 1),
    // `tui-r3-parse3`: `r3h_do_layout` (S2-02): the 10 `Id.run do …` definitions (`c3`, `sumList`,
    // `pick`, `loop`, `argLines`, `semis`, `semisLines`, `braces`, `nested`, `termIf`).
    ("node app: `Id` is a constant of Lean's library, which OxiLean does not load (it has its own prelude only): OxiLean does not elaborate what uses it yet", 10),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    // Round 3 (`tui-r3-fix2`): + 2, `r3f_cases_literal` `c8`, `c9`.
    ("node app: `Nat.noConfusion` is a name Lean generates for a declaration of its library (or reserves for it), which OxiLean does not load: OxiLean does not elaborate what uses it yet", 3),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    ("node app: `Nat.succ.injEq` is a name Lean generates for a declaration of its library (or reserves for it), which OxiLean does not load: OxiLean does not elaborate what uses it yet", 1),
    // Round 3e (`tui-r3-fix1`): 1 from the earlier fixtures (pin 1), 1 from the `r3e_` fixtures.
    ("node app: `Nat.succ_ne_zero` is a constant of Lean's library, which OxiLean does not load (it has its own prelude only): OxiLean does not elaborate what uses it yet", 2),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    ("node app: `Or.casesOn` is a name Lean generates for a declaration of its library (or reserves for it), which OxiLean does not load: OxiLean does not elaborate what uses it yet", 1),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    ("node app: `climb` refers to the declaration itself (`climb`): OxiLean does not elaborate recursion yet", 1),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    ("node app: `congrFun` is a constant of Lean's library, which OxiLean does not load (it has its own prelude only): OxiLean does not elaborate what uses it yet", 1),
    ("node app: `id` is a constant of Lean's library, which OxiLean does not load (it has its own prelude only): OxiLean does not elaborate what uses it yet", 1),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    ("node app: `spinUnsafe` refers to the declaration itself (`spinUnsafe`): OxiLean does not elaborate recursion yet", 1),
    // Round 3 (`tui-r3-fix2`, D3): structures, inductives and instances are named outcomes.
    ("node app: uses `Color` (line 21), which OxiLean did not elaborate", 1),
    // Fixer round 3: a `by` cut by a comment that never ends (`r3_comment_after_by`), Lean's
    // own error there.
    ("node by: elaboration function for `by` has not been implemented\n  failed to pretty print term (use 'set_option pp.rawOnError true' for raw representation)", 1),
    ("node fun: OxiLean does not elaborate a pattern-matching `fun` whose alternatives bind pattern variables or take several arguments yet: it needs Lean's match compilation, which is not ported", 1),
    // `tui-r3-parse3`: 2 -> 3, `r3h_where_fields` (S2-02): `f`'s `fun y => y + x`.
    ("node fun: OxiLean does not elaborate the notation `+` yet: Lean elaborates it as `HAdd.hAdd`, through a type class, and OxiLean's prelude has neither that class nor instance resolution", 3),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    ("node fun: Type mismatch\n  hq\nhas type\n  q\nbut is expected to have type\n  p", 2),
    ("node ident: Unknown identifier `foo_unknown`", 4),
    // Round 3 (`tui-r3-fix3`): `r3g_unknown_names`, Lean's errors there.
    ("node ident: Unknown identifier `hh`", 1),
    ("node ident: Unknown identifier `hp'`", 1),
    ("node ident: Unknown identifier `hp_typo`", 1),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    // Round 3 (`tui-r3-fix3`): + 1, `r3g_unknown_names`.
    ("node ident: Unknown identifier `hpp`", 2),
    ("node if: OxiLean does not elaborate the notation `≤` yet: Lean elaborates it as `LE.le`, through a type class, and OxiLean's prelude has neither that class nor instance resolution", 2),
    // Fixer round 3: the term-mode `let` bodies now read (`s18`, `v11`).
    ("node let: OxiLean does not elaborate the notation `+` yet: Lean elaborates it as `HAdd.hAdd`, through a type class, and OxiLean's prelude has neither that class nor instance resolution", 2),
    ("node match: OxiLean does not elaborate a `match` whose alternatives bind pattern variables (`hp`) yet: it needs Lean's match compilation, which is not ported", 2),
    ("node match: OxiLean does not elaborate a `match` with several scrutinees yet: it needs Lean's match compilation, which is not ported", 2),
    // Fixer round 3: `h ▸ e` (`r3_cut_declarations` `r1`, `r2`).
    ("node notation: OxiLean does not elaborate the notation `▸` yet: Lean elaborates it with its own elaborator function for `Lean.Parser.Term.subst`, which OxiLean does not have", 2),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    ("node projection: Invalid field `middle`: The environment does not contain `And.middle`, so it is not possible to project the field `middle` from an expression\n  h\nof type `p ∧ q`", 1),
    ("node projection: Invalid field `nonexistent`: The environment does not contain `And.nonexistent`, so it is not possible to project the field `nonexistent` from an expression\n  h\nof type `p ∧ q`", 1),
    // Round 3e (`tui-r3-fix1`): the `r3e_` fixtures.
    ("node projection: `List.length` is a constant of Lean's library, which OxiLean does not load (it has its own prelude only): OxiLean does not elaborate what uses it yet", 1),
    // Round 3 (`tui-r3-fix2`): the class fixtures `r3f_*` (D3 structures, classes,
    // instances, inductives, `mutual`; universe parameters; names through a namespace).
    ("body not reached: not elaborated: OxiLean does not elaborate `instance` declarations yet (it would have to check that `Nat` is a class and register the instance; OxiLean has no type classes). Lean may accept this declaration.", 1),
    ("body not reached: not elaborated: OxiLean does not elaborate universe parameters yet (`u`)", 4),
    ("body not reached: not elaborated: OxiLean does not elaborate universe parameters yet (`v`)", 2),
    ("body not reached: not elaborated: OxiLean does not elaborate universe parameters yet (`w`)", 2),
    ("body not reached: not elaborated: uses `Color` (line 1), which OxiLean did not elaborate", 3),
    ("body not reached: not elaborated: uses `Doc` (line 2), which OxiLean did not elaborate", 1),
    ("body not reached: not elaborated: uses `Even` (line 2), which OxiLean did not elaborate", 1),
    ("body not reached: not elaborated: uses `Geo.Vec2` (line 3), which OxiLean did not elaborate", 4),
    ("body not reached: not elaborated: uses `Hidden` (line 6), which OxiLean did not elaborate", 1),
    ("body not reached: not elaborated: uses `N.bad` (line 3), which OxiLean did not elaborate", 2),
    ("body not reached: not elaborated: uses `Pt` (line 11), which OxiLean did not elaborate", 1),
    ("body not reached: not elaborated: uses `Shape` (line 1), which OxiLean did not elaborate", 5),
    ("body not reached: not elaborated: uses `Vec` (line 1), which OxiLean did not elaborate", 1),
    ("body not reached: not elaborated: uses `Wrapper` (line 10), which OxiLean did not elaborate", 2),
    ("body not reached: not elaborated: uses `myNat` (line 14), which OxiLean did not elaborate", 1),
    ("body not reached: not elaborated: uses `pairFst` (line 3), which OxiLean did not elaborate", 1),
    ("body not reached: not elaborated: uses `γ` (line 16), which OxiLean did not elaborate", 1),
    ("node app: Lean resolves `Inner.i1` to `Outer.Inner.i1` through a namespace in force, and OxiLean does not resolve names through `open` and namespaces yet", 1),
    ("node fun: `Nat.noConfusion` is a name Lean generates for a declaration of its library (or reserves for it), which OxiLean does not load: OxiLean does not elaborate what uses it yet", 1),
    // `tui-r3-fix4`: the `r3i_` fixtures (no earlier fixture moved, measured with them set aside).
    ("body not reached: Unknown identifier `Foo.bar`", 1),
    ("body not reached: not elaborated: Lean resolves `some` to `Option.some` (an `export` alias of Lean's `Init`), a constant of Lean's library which OxiLean does not load (it has its own prelude only): OxiLean does not elaborate what uses it yet", 1),
    ("body not reached: not elaborated: OxiLean does not elaborate auto-bound implicit arguments yet: Lean binds the unknown name `foo` of the declaration's header as an implicit argument (`autoImplicit`)", 1),
    ("node anonymous constructor: invalid constructor ⟨...⟩, expected type must be known", 1),
    ("node app: Application type mismatch: The argument\n  hp\nhas type\n  p\nbut is expected to have type\n  p ↔ q\nin the application\n  propext hp", 1),
    ("node app: Lean resolves `default` to `Inhabited.default` (an `export` alias of Lean's `Init`), a constant of Lean's library which OxiLean does not load (it has its own prelude only): OxiLean does not elaborate what uses it yet", 1),
    ("node app: Lean resolves `max` to `Max.max` (an `export` alias of Lean's `Init`), a constant of Lean's library which OxiLean does not load (it has its own prelude only): OxiLean does not elaborate what uses it yet", 1),
    ("node app: Lean resolves `min` to `Min.min` (an `export` alias of Lean's `Init`), a constant of Lean's library which OxiLean does not load (it has its own prelude only): OxiLean does not elaborate what uses it yet", 1),
    ("node app: Lean resolves `toString` to `ToString.toString` (an `export` alias of Lean's `Init`), a constant of Lean's library which OxiLean does not load (it has its own prelude only): OxiLean does not elaborate what uses it yet", 1),
    ("node app: Unknown constant `String.beq`", 1),
    ("node app: Unknown identifier `eq_false_intro`", 1),
    ("node app: Unknown identifier `eq_true_intro`", 1),
    ("node app: Unknown identifier `inl`", 1),
    ("node app: Unknown identifier `succ`", 1),
    ("node app: `Nat.add` is a constant of Lean's library, which OxiLean does not load (it has its own prelude only): OxiLean does not elaborate what uses it yet", 1),
    ("node app: `Or.inl` is a constant of Lean's library, which OxiLean does not load (it has its own prelude only): OxiLean does not elaborate what uses it yet", 2),
    ("node app: `Prod.fst` is a constant of Lean's library, which OxiLean does not load (it has its own prelude only): OxiLean does not elaborate what uses it yet", 1),
    ("node app: the type of the function applied here is not known yet (Lean solves its postponed problems first, which OxiLean does not do)", 1),
    ("node ident: Unknown identifier `unit`", 1),
    ("node match: OxiLean does not elaborate a `match` whose alternatives bind pattern variables (`x`) yet: it needs Lean's match compilation, which is not ported", 1),
    ("node projection: Unknown constant `DecidableEq.decide`", 1),
    ("node projection: Unknown constant `Unit.rec`", 1),
    ("node projection: `Int` is a constant of Lean's library, which OxiLean does not load (it has its own prelude only): OxiLean does not elaborate what uses it yet", 1),
];

#[test]
fn gg_named_outcomes_pinned() {
    if crate::data_gate::absent() {
        return;
    }
    let got = named_outcomes();
    let want: BTreeMap<String, usize> = PINNED_NAMED_OUTCOMES
        .iter()
        .map(|(k, v)| (k.to_string(), *v))
        .collect();
    assert_eq!(got, want, "named outcomes");
}
