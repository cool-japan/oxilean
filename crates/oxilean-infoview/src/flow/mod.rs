//! The data-flow DAG of a term, the states of the two flow slots, and the elaborated header of a
//! declaration.
//!
//! # What the graph is built from
//!
//! The structure comes from the parsed term (the declaration's value, or a term argument of a
//! tactic): which part of an `if` is the condition, which the `else` branch, which patterns an
//! alternative has. The facts come from the term information the elaborator recorded
//! (`FrontendOptions::term_info`, step 3a): the elaborated term, its type, the expected type, the
//! locals in scope, the binders and the references, and where the elaborator stopped. A record
//! is joined to its surface node by byte range (the recorder's range may differ from the
//! parser's only by parentheses or whitespace around the term). Nothing is keyed on a name or a
//! message text.
//!
//! # Nodes
//!
//! Every node stands for one construct of the source, with dense ids equal to their index:
//!
//! | kind | the construct |
//! |---|---|
//! | `binding` | a parameter of the declaration (one node per name, at the name), a `let x := v; b`, a destructuring `let ⟨a, b⟩ := v; b`, a term-mode `have h : t := p; b`, a `suffices`; for a tactic term, each local it uses that it does not bind (its input, at the binder's name) |
//! | `lambda` | one binder of a `fun` (`fun x y => b` is a node for `x` covering the whole `fun`, holding a node for `y` that runs from `y` to the end), or a pattern-matching `fun` |
//! | `branch` | an `if … then … else`, a `match` |
//! | `condition` | the condition of an `if` |
//! | `condition_part` | an operand of a top-level `∧`, `∨`, `&&` or `||` of a condition (flattened through the same operator) |
//! | `match_scrutinee` | a scrutinee of a `match` |
//! | `result` | a value in result position: the term itself, looking through `fun`, `let`, `have`, `suffices` and the branches of `if` and `match` |
//! | `other` | any other value: a `let` value, a `have` proof, an argument that holds a nested construct, a `by` block inside a term, a `do` block |
//!
//! A value (an application, a literal, a name, a tuple, …) is one node, however deep; only the
//! constructs nested in it (a `fun` passed as an argument, an `if` inside a tuple) are nodes of
//! their own, as its parts, labelled by where they sit (`fn`, `arg 2`, `item 1`, `from`, …).
//! Types (binder types, ascriptions, `show` types) are not part of the data flow and have no
//! nodes.
//!
//! A construct the elaborator never reached (it has no record: it comes after the place where
//! the elaborator stopped) has no node. A construct where it stopped is one node with the
//! outcome `not_elaborated` and the cause; its parts that have records of their own are its
//! parts, the others have no node. An `if` or a `match` that did not elaborate is one
//! `not_elaborated` node with no parts at all: its branch structure was not built, so no
//! condition, scrutinee or alternative is shown under it (the errors inside it are listed on
//! the node).
//!
//! Each node carries: the source text, the range, the bound name (binding and lambda nodes,
//! with the range of the name and its type), the visible locals (`name : type`, in context
//! order, then the names the node binds, flagged `introduced`; the locals come from the record's
//! local context, so the names of a sibling scope never show), the elaborated term, its type and
//! the expected type (left out when they hold an unsolved metavariable), the outcome, the error
//! diagnostics inside its range, and `is_complete`.
//!
//! `is_complete`: the node elaborated, its term and type hold no unsolved metavariable, no error
//! lies inside its range, and every part is complete. A `by` block inside a term is never
//! complete: OxiLean's tactics build no proof term, so the block is admitted.
//!
//! # Edges
//!
//! - `part`: from a construct to a part its value flows through, labelled by the part's role
//!   (`value` and `body` of a `let`, `proof` and `body` of a `have`, `body` of a `fun`, `if`,
//!   `then` and `else`, `match` and `| pattern =>` of a `match`, `part` of a condition, `fn`,
//!   `arg k`, …). A part's range lies inside its construct's.
//! - `use`: from a binding or lambda node to a node that uses its name. **One edge per binding
//!   and using node**, with the number of uses (`uses`): the using node is the innermost node
//!   whose range holds the reference, so a name used three times in one application gives one
//!   edge with `uses = 3`, not three edges. (Every use as an edge of its own would give a box
//!   with tens of incoming edges.) A node used by several others has several incoming edges:
//!   the graph is a DAG, not a tree. A name used in a type inside a node (the type of a
//!   `have`, of an ascription) counts as a use by that node.
//!
//! `order` numbers the edges leaving a node: its parts in source order, then its uses.
//!
//! # The current node
//!
//! The innermost node whose range holds the cursor ([`BuiltDag::node_at`], a scan of the node
//! ranges kept beside the graph: nothing is rebuilt); none when the cursor is between the parts
//! of the term (for example between two parameters).
//!
//! # The slots
//!
//! [`slots_at`] decides the state of both slots for a cursor (see there). The graphs of a file
//! are built once per elaboration and declaration and kept in a [`FlowGraphs`]; a cursor move
//! picks the graph and the current node only.
//!
//! # The header
//!
//! [`DeclFlows::signature`]: the parameter types from their binder records and the result type
//! from the record of the type written after the colon, printed by the readable printer of
//! the infoview; `not_elaborated` with the elaborator's first error in the header when it
//! stopped there.

pub mod analyse;
pub mod build;
pub mod records;
pub mod signature;
pub mod slots;

pub use analyse::{analyse, BodyFlow, DeclFlows, TacticTerm};
pub use build::BuiltDag;
pub use slots::{innermost_decl, slots_at, FlowGraphs, Unparsed};
