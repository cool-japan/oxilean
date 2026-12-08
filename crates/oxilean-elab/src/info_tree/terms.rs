//! Term, binder and reference information of the info tree, and how the elaborator records it.
//!
//! When a declaration is elaborated with a recording builder (the frontend's
//! `FrontendOptions::term_info`, through the builder of the declaration's
//! [`crate::ElabContext`]), every node of the surface term gets a node in the tree:
//!
//! - [`InfoData::TermInfo`] ([`TermData`]): the elaborated expression, its type, the expected type
//!   when there was one, and the local context at that point;
//! - [`InfoData::BinderInfo`] ([`BinderData`]) for every binder the source writes (`fun`, `∀`,
//!   `∃`, `let`, `have`, `suffices`, the parameters of a declaration), at the binder's name;
//! - [`InfoData::RefInfo`] ([`RefData`]) for every name that refers to a local or a constant,
//!   with the range of its definition when that is in the same file;
//! - an [`InfoTree::Context`] node ([`ContextOrigin::Binder`]) from the point where a binder's
//!   local enters scope to the point where it leaves it;
//! - [`InfoData::NotElaborated`] ([`NotElaboratedData`]) where the elaborator stopped: the
//!   construct's form and the error, below the information recorded up to that point. No type
//!   is invented for it.
//!
//! The elaborator sometimes elaborates a term twice (against the expected type first, then
//! without it). A node that opens again under the same parent at the same range replaces the
//! earlier attempt: that node and every later sibling are dropped ([`InfoTreeBuilder::open_term`]).

use std::collections::HashMap;
use std::rc::Rc;

use oxilean_kernel::{Expr, FVarId, Name};

use super::types::{BinderKind, Info, InfoData, InfoTree, InfoTreeBuilder, LocalContextEntry};

/// A local context, shared between the nodes recorded while it did not change.
pub type SharedLctx = Rc<[LocalContextEntry]>;

/// The printed forms of a term node (the readable printer of the traced tactics,
/// `crate::tactic::trace::pp`: names, not de Bruijn indices), filled at the end of the
/// declaration with the solved metavariables substituted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TermText {
    /// The expression (every node is printed: the cost is the sum of the sizes of the
    /// recorded subterms, measured in step 3a's G-e).
    pub expr: Option<String>,
    /// Its type, when it could be inferred.
    pub ty: Option<String>,
    /// The expected type, when there was one.
    pub expected: Option<String>,
}

/// An elaborated term.
#[derive(Clone, Debug)]
pub struct TermData {
    /// The surface form (`ident`, `app`, `fun`, `forall`, `let`, …).
    pub form: &'static str,
    /// The elaborated expression (solved metavariables substituted at the end of the
    /// declaration).
    pub expr: Expr,
    /// Its type, when the type inferencer could compute it (never invented).
    pub ty: Option<Expr>,
    /// The type the term was elaborated against, when there was one.
    pub expected: Option<Expr>,
    /// The locals in scope (in context order).
    pub lctx: SharedLctx,
    /// The printed forms, once the declaration is finished.
    pub text: Option<TermText>,
}

impl TermData {
    /// A term node with an expression and a type, no expected type and an empty context.
    pub fn new(expr: Expr, ty: Expr) -> Self {
        TermData {
            form: "term",
            expr,
            ty: Some(ty),
            expected: None,
            lctx: Rc::from(Vec::new()),
            text: None,
        }
    }
}

/// Which construct a binder belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinderOrigin {
    /// `fun x => …`.
    Fun,
    /// `∀ x, …`, `(x : A) → …`, the binder of `∃ x, …`.
    Forall,
    /// `let x := …`.
    Let,
    /// `have h : t := …` in a term.
    Have,
    /// `suffices h : t from …`.
    Suffices,
    /// A parameter of a declaration (before its colon), or a section variable it takes.
    Signature,
    /// A parameter of a `where` function.
    Where,
    /// A variable of a `match` pattern (or of a pattern `fun`).
    Pattern,
    /// The declared name of a command (a constant).
    Declaration,
    /// A name a tactic binds (`intro h`, a `cases` alternative's names, an `rcases` pattern's).
    Tactic,
}

/// A binder the source writes.
#[derive(Clone, Debug)]
pub struct BinderData {
    /// The bound name as written.
    pub name: Name,
    /// The local the elaborator made for it.
    pub fvar: Option<FVarId>,
    /// Its type, when known.
    pub ty: Option<Expr>,
    /// Explicit, implicit, …
    pub kind: BinderKind,
    /// The construct.
    pub origin: BinderOrigin,
    /// A pattern variable (of a `match` alternative). OxiLean does not elaborate patterns yet, so
    /// it records none; the field is what the oracle compares.
    pub pattern: bool,
    /// The locals in scope at the binder (before it).
    pub lctx: SharedLctx,
    /// The type, printed at the end of the declaration.
    pub ty_text: Option<String>,
    /// Whether the printed type is spelled as Lean spells it, by construction (see
    /// `crate::tactic::trace::render::printers_agree`).
    pub printers_agree: bool,
}

/// What a reference refers to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefTarget {
    /// A local; `def` is the byte range of its binder's name, when the source writes one.
    Local {
        /// The local.
        fvar: FVarId,
        /// The binder's name range.
        def: Option<(usize, usize)>,
    },
    /// A constant; `def` is the byte range of its declared name when it is declared in the same
    /// file.
    Const {
        /// The declared name's range.
        def: Option<(usize, usize)>,
    },
}

impl RefTarget {
    /// The definition's byte range, when known.
    pub fn def(&self) -> Option<(usize, usize)> {
        match self {
            RefTarget::Local { def, .. } | RefTarget::Const { def } => *def,
        }
    }
}

/// A name in the source that refers to a local or a constant.
#[derive(Clone, Debug)]
pub struct RefData {
    /// The full name of a constant, the name of a local.
    pub name: Name,
    /// What it refers to.
    pub target: RefTarget,
    /// The type of what it refers to.
    pub ty: Option<Expr>,
    /// The type, printed at the end of the declaration.
    pub ty_text: Option<String>,
    /// Documentation, when known.
    pub doc: Option<String>,
}

/// A construct the elaborator did not finish.
#[derive(Clone, Debug)]
pub struct NotElaboratedData {
    /// The surface form.
    pub form: &'static str,
    /// Why: the elaborator's error.
    pub cause: String,
    /// The locals in scope.
    pub lctx: SharedLctx,
}

/// Where the locals of a context node come from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ContextOrigin {
    /// Not said (contexts built by hand).
    #[default]
    Other,
    /// A binder: its local is in scope inside the node.
    Binder,
}

/// A section variable of the scope of the command being elaborated, as Lean's local context
/// holds it (Lean elaborates a command's header, and a definition's body, with every variable
/// of the scope in its context, and keeps the ones the declaration uses afterwards).
#[derive(Clone, Debug, PartialEq)]
pub struct SectionLocal {
    /// The name as Lean shows it (`inst✝` for an anonymous instance-implicit variable).
    pub shown: String,
    /// The name the `variable` command writes (`_` for an anonymous one).
    pub written: String,
    /// The type shown for it: the written type (the variable is not a local of this
    /// declaration's elaboration unless it is taken).
    pub ty: Expr,
    /// Whether the declaration takes it: then a local of the elaboration binds it (one of
    /// [`TermRecording::section_fvars`]), and that local shows in its place.
    pub taken: bool,
}

/// What the recording needs besides the tree: the source, and the definitions seen so far.
#[derive(Clone, Debug)]
pub struct TermRecording {
    /// Character offsets to bytes.
    pub positions: oxilean_parse::PositionMap,
    /// The tokens of the source (binder names are found among them).
    pub tokens: Rc<[oxilean_parse::Token]>,
    /// The binder name range (bytes) of every name written in a binder of the node being
    /// elaborated, keyed by the address of the name's text in the surface tree.
    pub name_ranges: HashMap<usize, (usize, usize)>,
    /// The binder name range of every local in scope recorded with a binder (an entry leaves
    /// with its scope: the elaborator reuses free variables).
    pub binder_of: HashMap<FVarId, (usize, usize)>,
    /// The binder name range of every local ever recorded with a binder in the declaration (for
    /// the references of the `by` blocks elaborated after the term, see
    /// `crate::elaborate::term_info`).
    pub binder_hist: HashMap<FVarId, (usize, usize)>,
    /// How locals show in the recorded contexts: `None` hides one (the anonymous local of an
    /// arrow `A → B`, which Lean's context does not have), a name renames one (`fun _` binds
    /// `x✝`).
    pub display: HashMap<FVarId, Option<String>>,
    /// The constants declared in this file so far, with the range of their declared names.
    pub consts: HashMap<String, (usize, usize)>,
    /// The section variables declared so far (`variable (n : Nat)`), with the range of their
    /// names: a declaration takes them as binders its source does not write.
    pub section_vars: HashMap<String, (usize, usize)>,
    /// The character offset where the binder names of the current declaration's signature start
    /// (its declared name's end): the folded signature nodes start at the first binder's type.
    pub names_from: Option<usize>,
    /// The character span of the current command.
    pub command_span: Option<(usize, usize)>,
    /// The section variables of the current command's scope, in order (empty outside a scope
    /// with variables, and in the legacy pipelines).
    pub section_context: Vec<SectionLocal>,
    /// Whether [`TermRecording::section_context`] is in the recorded contexts: in a command's
    /// header and a definition's body; not in a theorem's proof, whose context holds the taken
    /// variables only (real Lean 4.37: `theorem t (h : q) : q := h` after `variable (p q : Prop)`
    /// shows `p q h` in the header, `q h` in the proof).
    pub section_active: bool,
    /// The locals that bind a taken section variable (by its written name).
    pub section_fvars: HashMap<FVarId, String>,
    /// Cache of the last local-context snapshot, with the free variables it was taken of.
    pub(crate) last_lctx: Option<(Rc<[FVarId]>, SharedLctx)>,
}

impl TermRecording {
    /// A recording over `source`.
    pub fn new(source: &str) -> Self {
        let tokens: Vec<oxilean_parse::Token> = oxilean_parse::Lexer::new(source)
            .tokenize()
            .into_iter()
            .filter(|t| !matches!(t.kind, oxilean_parse::TokenKind::Eof))
            .collect();
        TermRecording {
            positions: oxilean_parse::PositionMap::new(source),
            tokens: Rc::from(tokens),
            name_ranges: HashMap::new(),
            binder_of: HashMap::new(),
            binder_hist: HashMap::new(),
            display: HashMap::new(),
            consts: HashMap::new(),
            section_vars: HashMap::new(),
            names_from: None,
            command_span: None,
            section_context: Vec::new(),
            section_active: false,
            section_fvars: HashMap::new(),
            last_lctx: None,
        }
    }
}

/// A position of the builder, to come back to ([`InfoTreeBuilder::rollback`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Checkpoint {
    depth: usize,
    children: usize,
}

impl InfoTreeBuilder {
    /// The term recording, when this builder records terms.
    pub fn terms(&self) -> Option<&TermRecording> {
        self.terms.as_deref()
    }
    /// The term recording, mutably.
    pub fn terms_mut(&mut self) -> Option<&mut TermRecording> {
        self.terms.as_deref_mut()
    }
    /// Starts recording terms over `source` (binder names are read from it).
    pub fn record_terms(&mut self, source: &str) {
        self.terms = Some(Box::new(TermRecording::new(source)));
    }
    /// Whether this builder records term information.
    pub fn records_terms(&self) -> bool {
        self.is_enabled() && self.terms.is_some()
    }
    /// The current position.
    pub fn checkpoint(&self) -> Checkpoint {
        Checkpoint {
            depth: self.stack.len(),
            children: self.current_children().len(),
        }
    }
    /// Drops everything recorded after `cp` (frames opened after it, children added after it).
    pub fn rollback(&mut self, cp: Checkpoint) {
        self.stack.truncate(cp.depth);
        let len = cp.children;
        match self.stack.last_mut() {
            Some(frame) => frame.children.truncate(len),
            None => self.roots.truncate(len),
        }
    }
    fn current_children(&self) -> &[InfoTree] {
        match self.stack.last() {
            Some(frame) => &frame.children,
            None => &self.roots,
        }
    }
    /// Opens a term node at the byte range `(start, end)` (its data is set by
    /// [`InfoTreeBuilder::close_term`]); returns the depth to close it at. A node that opens
    /// again under the same parent at the same range replaces the earlier attempt: that node and
    /// the later siblings inside its range (what the attempt left) are dropped. Later siblings
    /// outside it stay: they are other terms (`constructor <;> first | exact h.1 | exact h.2`
    /// elaborates `h.1` again on the second goal, after `h.2` on the first).
    pub fn open_term(&mut self, start: usize, end: usize, form: &'static str) -> usize {
        let siblings = match self.stack.last_mut() {
            Some(frame) => &mut frame.children,
            None => &mut self.roots,
        };
        if let Some(i) = siblings
            .iter()
            .position(|c| core_term_range(c) == Some((start, end)))
        {
            let later = siblings.split_off(i);
            siblings.extend(
                later
                    .into_iter()
                    .skip(1)
                    .filter(|c| !c.range().is_none_or(|r| start <= r.0 && r.1 <= end)),
            );
        }
        let depth = self.stack.len();
        let pending = InfoData::NotElaborated(Box::new(NotElaboratedData {
            form,
            cause: "the elaboration of this term did not finish".to_string(),
            lctx: Rc::from(Vec::new()),
        }));
        self.push_info(start, end, pending);
        depth
    }
    /// Closes the term node opened at `depth` with `data`; frames still open above it (scopes
    /// left open by an error path) are closed inside it first.
    pub fn close_term(&mut self, depth: usize, data: InfoData) {
        if self.stack.len() <= depth {
            return;
        }
        let leaked = self.unwind_to(depth + 1);
        if let Some(frame) = self.stack.last_mut() {
            if let Some(info) = frame.info.as_mut() {
                info.data = data;
            }
        }
        self.close_frame();
        // Planted fault (gate G-b): a scope left open leaks into the following siblings.
        if crate::tactic::trace::faults::active(
            crate::tactic::trace::faults::TraceFault::TermScopeNotClosed,
        ) {
            for (lctx, origin) in leaked {
                self.open_scope(None, lctx, origin);
            }
        }
    }
    /// Pops frames until `depth` frames are left; returns the contexts popped (innermost last).
    fn unwind_to(&mut self, depth: usize) -> Vec<(Vec<LocalContextEntry>, ContextOrigin)> {
        let mut leaked = Vec::new();
        while self.stack.len() > depth {
            if let Some(frame) = self.stack.last() {
                if frame.is_context {
                    leaked.push((frame.lctx.clone(), frame.origin.clone()));
                }
            }
            self.close_frame();
        }
        leaked.reverse();
        leaked
    }
    /// Opens a context node holding `lctx` (locals entering scope); its range is that of its
    /// children, set when it closes.
    pub fn open_scope(
        &mut self,
        range: Option<(usize, usize)>,
        lctx: Vec<LocalContextEntry>,
        origin: ContextOrigin,
    ) -> usize {
        let depth = self.stack.len();
        self.push_context(range, lctx);
        if let Some(frame) = self.stack.last_mut() {
            frame.origin = origin;
        }
        depth
    }
    /// Closes the context opened at `depth` (and anything still open inside it).
    pub fn close_scope(&mut self, depth: usize) {
        if crate::tactic::trace::faults::active(
            crate::tactic::trace::faults::TraceFault::TermScopeNotClosed,
        ) {
            return;
        }
        while self.stack.len() > depth {
            self.close_frame();
        }
    }
    /// The range of the innermost open frame when it is a term node.
    pub fn open_term_range(&self) -> Option<(usize, usize)> {
        let frame = self.stack.last()?;
        if frame.is_context {
            return None;
        }
        let info = frame.info.as_ref()?;
        info.data.is_term_node().then_some(info.stx_range)
    }
    /// Closes every term node and binder scope still open above the innermost frame that is
    /// neither (the command's node): what an error path left open.
    pub fn close_open_terms(&mut self) {
        while let Some(frame) = self.stack.last() {
            let term =
                !frame.is_context && frame.info.as_ref().is_some_and(|i| i.data.is_term_node());
            let scope = frame.is_context && frame.origin != ContextOrigin::Other;
            if !(term || scope) {
                break;
            }
            self.close_frame();
        }
    }
    /// Adds a finished leaf under the current node.
    pub fn add_info_leaf(&mut self, start: usize, end: usize, data: InfoData) {
        self.add_leaf(start, end, data);
    }
    /// Adds a finished tree under the current node.
    pub fn add_tree(&mut self, tree: InfoTree) {
        if !self.is_enabled() {
            return;
        }
        match self.stack.last_mut() {
            Some(frame) => frame.children.push(tree),
            None => self.roots.push(tree),
        }
    }
    /// The children of the current node from index `from` on, taken out of it.
    pub fn take_children_from(&mut self, from: usize) -> Vec<InfoTree> {
        let siblings = match self.stack.last_mut() {
            Some(frame) => &mut frame.children,
            None => &mut self.roots,
        };
        if from >= siblings.len() {
            return Vec::new();
        }
        siblings.split_off(from)
    }
    /// The number of children of the current node.
    pub fn child_count(&self) -> usize {
        self.current_children().len()
    }
    /// The children of the current node from index `from` on, mutably.
    pub fn children_from_mut(&mut self, from: usize) -> &mut [InfoTree] {
        let siblings = match self.stack.last_mut() {
            Some(frame) => &mut frame.children,
            None => &mut self.roots,
        };
        let from = from.min(siblings.len());
        &mut siblings[from..]
    }
}

/// The range of a term node, through the parenthesis nodes around it.
fn core_term_range(tree: &InfoTree) -> Option<(usize, usize)> {
    match tree {
        InfoTree::Node { info, children } if info.data.is_term_node() => {
            if info.data.term_form() == Some("paren") {
                children.first().and_then(core_term_range)
            } else {
                Some(info.stx_range)
            }
        }
        _ => None,
    }
}

impl InfoTreeBuilder {
    /// Wraps the last child of the current node in a node at `(start, end)` with `data` (the
    /// parentheses around a term).
    pub fn wrap_last_child(&mut self, start: usize, end: usize, data: InfoData) {
        let siblings = match self.stack.last_mut() {
            Some(frame) => &mut frame.children,
            None => &mut self.roots,
        };
        if let Some(child) = siblings.pop() {
            siblings.push(InfoTree::Node {
                info: Info::new(start, end, data),
                children: vec![child],
            });
        }
    }
}

impl InfoData {
    /// The surface form of a term node.
    pub fn term_form(&self) -> Option<&'static str> {
        match self {
            InfoData::TermInfo(t) => Some(t.form),
            InfoData::NotElaborated(n) => Some(n.form),
            _ => None,
        }
    }
    /// Whether this is a term node ([`InfoData::TermInfo`] or [`InfoData::NotElaborated`]).
    pub fn is_term_node(&self) -> bool {
        matches!(self, InfoData::TermInfo(_) | InfoData::NotElaborated(_))
    }
}

impl Info {
    /// The term data of a term node.
    pub fn term(&self) -> Option<&TermData> {
        match &self.data {
            InfoData::TermInfo(t) => Some(t),
            _ => None,
        }
    }
}
