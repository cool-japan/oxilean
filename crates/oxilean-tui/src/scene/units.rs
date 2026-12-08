//! What the tableau (mode 2) and the compact tree (mode 3) draw of a proof DAG: one box or row
//! per written tactic, not one per node.
//!
//! The DAG holds every node of Lean's info tree, because the cursor rule needs them all (Lean's
//! infoview shows the goals of the `by` token, of the `·` token, of a `;`). For a reader they are
//! the same step drawn two or three times. So:
//!
//! - **Not drawn** (they stay in the DAG and the cursor still selects them): the `by` token
//!   ([`NodeKind::ByToken`]), the `·` token ([`NodeKind::FocusDot`]), the separators
//!   ([`NodeKind::Separator`]), the `case tag =>` / `next =>` header ([`NodeKind::CaseHeader`],
//!   folded into its `case` / `next` tactic, whose text holds it), and the part of a run that
//!   has a single part ([`NodeKind::Part`]: its text is the tactic's text).
//! - **One unit per written thing**: the runs of a written tactic (`all_goals t`, `t₁ <;> t₂`,
//!   a tactic inside `repeat`) are one unit, drawn once; so are the runs of a block, of a part
//!   and of an alternative's header. A unit is keyed by its node kind and source range, and is
//!   represented by its first node (the run that started first).
//! - **Drawn**: the blocks, the written tactics, the parts of a run with more than one part, and
//!   the headers of the alternatives of `cases` / `induction`.
//!
//! A node that is not drawn is represented by its nearest drawn ancestor in the step nesting
//! (the block of a `by` token, the bullet of a `·`, the tactic of a part or a header, the
//! enclosing tactic of a separator), so a cursor on it highlights that unit.
//!
//! In the tableau, a unit's parents are the drawn units of its members' lineage parents (a
//! parent that is not drawn is replaced by its own lineage parent, until a drawn one is
//! reached); the first member's is the primary parent, under which the box is placed. In the
//! compact tree, a unit hangs under the drawn unit of its first member's nearest drawn step
//! ancestor: a bullet is the parent of every tactic inside it.

use oxilean_infoview::protocol::{NodeKind, Position, ProofDag};
use std::collections::BTreeMap;

/// Whether `node` of `dag` is left out of the drawing (see the module documentation).
pub fn hidden(dag: &ProofDag, node: usize) -> bool {
    let Some(n) = dag.nodes.get(node) else {
        return true;
    };
    match n.kind {
        NodeKind::ByToken | NodeKind::FocusDot | NodeKind::Separator | NodeKind::CaseHeader => true,
        NodeKind::Part => {
            let parts = n.step_parent.and_then(|p| dag.nodes.get(p)).map_or(1, |p| {
                p.step_children
                    .iter()
                    .filter(|c| dag.nodes.get(**c).is_some_and(|k| k.kind == NodeKind::Part))
                    .count()
            });
            parts <= 1
        }
        NodeKind::Block | NodeKind::Tactic | NodeKind::AltHeader => false,
        // A kind of a newer server (Unknown, or a variant of a newer protocol crate): drawn,
        // never silently dropped.
        _ => false,
    }
}

/// The drawn units of a proof DAG.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Units {
    /// For every node, the node that represents it on screen: the first node of its unit, or of
    /// its nearest drawn step ancestor's unit (`None`: a hidden node with no drawn ancestor).
    pub rep: Vec<Option<usize>>,
    /// The representatives, in node order.
    pub reps: Vec<usize>,
    /// For every representative, the nodes of its unit (its runs), in node order; empty for
    /// the other nodes.
    pub members: Vec<Vec<usize>>,
}

impl Units {
    /// The units of `dag`.
    pub fn of(dag: &ProofDag) -> Self {
        let n = dag.nodes.len();
        let mut rep: Vec<Option<usize>> = vec![None; n];
        let mut members: Vec<Vec<usize>> = vec![Vec::new(); n];
        let mut reps = Vec::new();
        let mut by_key: BTreeMap<(String, Position, Position), usize> = BTreeMap::new();
        for node in &dag.nodes {
            if hidden(dag, node.id) {
                continue;
            }
            let key = (format!("{:?}", node.kind), node.range.start, node.range.end);
            let first = *by_key.entry(key).or_insert(node.id);
            rep[node.id] = Some(first);
            if first == node.id {
                reps.push(node.id);
            }
            if let Some(m) = members.get_mut(first) {
                m.push(node.id);
            }
        }
        // Hidden nodes: their nearest drawn step ancestor's unit (ids are a pre-order of the
        // step nesting, so the ancestor is settled first).
        for node in &dag.nodes {
            if rep[node.id].is_some() {
                continue;
            }
            rep[node.id] = node
                .step_parent
                .filter(|&p| p < node.id)
                .and_then(|p| rep.get(p).copied().flatten());
        }
        Self { rep, reps, members }
    }

    /// The representative of `node` (see [`Units::rep`]).
    pub fn rep_of(&self, node: usize) -> Option<usize> {
        self.rep.get(node).copied().flatten()
    }

    /// Whether `node` is a representative (its unit is drawn as `node`).
    pub fn is_rep(&self, node: usize) -> bool {
        self.rep_of(node) == Some(node)
    }

    /// The nodes of the unit of representative `rep`.
    pub fn members_of(&self, rep: usize) -> &[usize] {
        self.members.get(rep).map_or(&[], Vec::as_slice)
    }

    /// The drawn unit standing for the lineage parent `parent` of a node: `parent`'s own unit
    /// when it is drawn, else that of its nearest drawn lineage ancestor.
    pub fn lineage_unit(&self, dag: &ProofDag, parent: usize) -> Option<usize> {
        let mut at = Some(parent);
        let mut hops = 0;
        while let Some(p) = at {
            if !hidden(dag, p) {
                return self.rep_of(p);
            }
            hops += 1;
            if hops > dag.nodes.len() {
                return None;
            }
            at = dag.nodes.get(p).and_then(|k| k.parent);
        }
        None
    }

    /// The parents of the unit of `rep` in the tableau, the primary one first, without
    /// repeats and without the unit itself.
    pub fn lineage_parents(&self, dag: &ProofDag, rep: usize) -> Vec<usize> {
        let mut out = Vec::new();
        for &m in self.members_of(rep) {
            let p = dag
                .nodes
                .get(m)
                .and_then(|k| k.parent)
                .and_then(|p| self.lineage_unit(dag, p));
            if let Some(p) = p.filter(|p| *p != rep && !out.contains(p)) {
                out.push(p);
            }
        }
        out
    }

    /// The parent of the unit of `rep` in the compact tree: the unit of its first member's
    /// nearest drawn step ancestor.
    pub fn step_parent(&self, dag: &ProofDag, rep: usize) -> Option<usize> {
        let first = *self.members_of(rep).first()?;
        let mut at = dag.nodes.get(first).and_then(|n| n.step_parent);
        let mut hops = 0;
        while let Some(p) = at {
            if !hidden(dag, p) {
                return self.rep_of(p).filter(|r| *r != rep);
            }
            hops += 1;
            if hops > dag.nodes.len() {
                return None;
            }
            at = dag.nodes.get(p).and_then(|n| n.step_parent);
        }
        None
    }
}
