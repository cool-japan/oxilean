//! **Iterative walks that rebuild a tree's source information, and the iterative `Debug`** (W10,
//! decision N3.5 of the native design and the W9 carry-over "`Syntax` Debug recursive", N8; step
//! S0b).
//!
//! A tree from the parser can be as deep as a left-associated chain is long (the W9 gatekeeper's
//! fix GK-4), deeper than a thread's stack allows a recursive walk. The hand-written parsers of
//! W10 rewrite the information of trees they get from an inner run (`alignSyntax`,
//! `Mathlib/Util/Superscript.lean:167-175`; `extendLastTrailing`,
//! `Lean/DocString/Parser.lean:171-196`; `setStartLeading`, `Parser.lean:1670-1678`), which Lean
//! writes as structural recursion; here they are loops with an explicit stack:
//!
//! * [`Syntax::map_infos`]: every `SourceInfo` of the tree mapped (nodes, atoms, identifiers, and
//!   the raw text of identifiers), as `alignSyntax` does;
//! * [`Syntax::map_last_info`]: the information of the last atom or identifier that the function
//!   accepts, from the back, as `extendLastTrailing` does;
//! * [`Syntax::map_head_info`]: `setHeadInfo` of the function of `getHeadInfo?`, as
//!   `setStartLeading` does.
//!
//! The `Debug` of [`Syntax`] and [`SyntaxNode`] writes exactly what `#[derive(Debug)]` wrote (both
//! `{:?}` and `{:#?}`), with a work list instead of recursion.

use super::{SourceInfo, Syntax, SyntaxAtom, SyntaxIdent, SyntaxNode};
use std::fmt;

impl Syntax {
    /// Every `SourceInfo` of the tree mapped by `f`, and the raw text of every identifier by
    /// `raw` (`alignSyntax`, `Mathlib/Util/Superscript.lean:167-175`: `.node (alignInfo info) kind
    /// (args.map alignSyntax)`, `.atom (alignInfo info) val`, `.ident (alignInfo info)
    /// (alignSubstr rawVal) val preresolved`). The calls come in Lean's order of evaluation: a
    /// node's information before its children, children from the front, an identifier's
    /// information before its raw text.
    ///
    /// Lean's `rawVal` is a substring with positions; this crate keeps the raw text only
    /// ([`SyntaxIdent::raw_val`]), so `raw` gets the identifier as it was (its information and
    /// its raw text) and returns the new raw text. Values, kinds and `missing` are kept.
    /// Iterative (post-order with an explicit stack).
    pub fn map_infos(
        &self,
        f: &mut dyn FnMut(&SourceInfo) -> SourceInfo,
        raw: &mut dyn FnMut(&SyntaxIdent) -> Box<str>,
    ) -> Syntax {
        struct Frame<'a> {
            node: &'a SyntaxNode,
            info: SourceInfo,
            next: usize,
            args: Vec<Syntax>,
        }
        let Syntax::Node(root) = self else {
            return map_leaf(self, f, raw);
        };
        // `f` of a node is called when the node is entered (before its children).
        let root_info = f(&root.info);
        let mut stack = vec![Frame {
            node: root,
            info: root_info,
            next: 0,
            args: Vec::with_capacity(root.args.len()),
        }];
        loop {
            let Some(top) = stack.last_mut() else {
                return Syntax::Missing;
            };
            if let Some(child) = top.node.args.get(top.next) {
                top.next += 1;
                match child {
                    Syntax::Node(node) => {
                        let info = f(&node.info);
                        stack.push(Frame {
                            node,
                            info,
                            next: 0,
                            args: Vec::with_capacity(node.args.len()),
                        });
                    }
                    other => {
                        let built = map_leaf(other, f, raw);
                        top.args.push(built);
                    }
                }
            } else {
                let Some(frame) = stack.pop() else {
                    return Syntax::Missing;
                };
                let built = Syntax::node(frame.info, frame.node.kind.clone(), frame.args);
                match stack.last_mut() {
                    Some(parent) => parent.args.push(built),
                    None => return built,
                }
            }
        }
    }

    /// The information of the last atom or identifier, from the back, for which `f` gives
    /// `Some`, replaced by it (`extendLastTrailing.go`, `Lean/DocString/Parser.lean:171-196`: the
    /// children of a node from the last to the first, stopping at the first leaf that is
    /// changed; a leaf `f` refuses is passed over, as Lean's `go` passes over a token whose
    /// information is not `original`). The information of nodes is neither read nor changed;
    /// `missing` is passed over. The flag is `true` when a leaf was changed; otherwise the tree
    /// comes back unchanged. Iterative.
    pub fn map_last_info(
        &self,
        f: &mut dyn FnMut(&SourceInfo) -> Option<SourceInfo>,
    ) -> (Syntax, bool) {
        // Arena of visited trees: (tree, parent entry, index in the parent's children).
        let mut arena: Vec<(&Syntax, usize, usize)> = vec![(self, usize::MAX, 0)];
        let mut stack = vec![0usize];
        let mut found = None;
        while let Some(e) = stack.pop() {
            let stx = arena[e].0;
            match stx {
                Syntax::Atom(_) | Syntax::Ident(_) => {
                    let info = stx.get_info().unwrap_or_default();
                    if let Some(new_info) = f(&info) {
                        found = Some((e, stx.set_info(new_info)));
                        break;
                    }
                }
                Syntax::Node(node) => {
                    // Pushed from the front, so the last child is visited first.
                    for (i, child) in node.args.iter().enumerate() {
                        arena.push((child, e, i));
                        stack.push(arena.len() - 1);
                    }
                }
                Syntax::Missing => {}
            }
        }
        let Some((mut e, mut built)) = found else {
            return (self.clone(), false);
        };
        while arena[e].1 != usize::MAX {
            let (_, parent, i) = arena[e];
            if let Syntax::Node(node) = arena[parent].0 {
                let mut args = node.args.clone();
                args[i] = built;
                built = Syntax::node(node.info, node.kind.clone(), args);
            }
            e = parent;
        }
        (built, true)
    }

    /// `stx.setHeadInfo (f info)` where `info` is `stx.getHeadInfo?` (`setStartLeading`,
    /// `Lean/DocString/Parser.lean:1670-1678`); the tree unchanged when there is no head
    /// information. `getHeadInfo?` stops at a node that has information
    /// ([`Syntax::get_head_info_opt`]) and `setHeadInfo` writes the first atom or identifier
    /// ([`Syntax::set_head_info`]); on a tree from the parser (information on atoms and
    /// identifiers only) both are the first leaf's. Iterative (both walks are).
    pub fn map_head_info(&self, f: &mut dyn FnMut(&SourceInfo) -> SourceInfo) -> Syntax {
        match self.get_head_info_opt() {
            Some(info) => self.set_head_info(f(&info)),
            None => self.clone(),
        }
    }
}

/// An atom, identifier or `missing` of [`Syntax::map_infos`] mapped.
fn map_leaf(
    stx: &Syntax,
    f: &mut dyn FnMut(&SourceInfo) -> SourceInfo,
    raw: &mut dyn FnMut(&SyntaxIdent) -> Box<str>,
) -> Syntax {
    match stx {
        Syntax::Atom(atom) => Syntax::atom(f(&atom.info), &atom.val),
        Syntax::Ident(ident) => {
            let info = f(&ident.info);
            let raw_val = raw(ident);
            Syntax::Ident(std::sync::Arc::new(SyntaxIdent {
                info,
                raw_val,
                val: ident.val.clone(),
                preresolved: ident.preresolved.clone(),
            }))
        }
        Syntax::Missing => Syntax::Missing,
        Syntax::Node(_) => stx.clone(),
    }
}

/// One piece of the `Debug` output still to write.
enum Task<'a> {
    /// A tree, at the indentation of the line it starts on (pretty form).
    Tree(&'a Syntax, usize),
    /// The `SyntaxNode { … }` part of a node, at its indentation.
    Body(&'a SyntaxNode, usize),
    /// Text as it is.
    Text(String),
}

fn indent(n: usize) -> String {
    " ".repeat(n)
}

/// A field value as `#[derive(Debug)]` writes it inside a structure: `{:?}`, or `{:#?}` with
/// every line after the first indented to the field's level (what the standard library's pad
/// adapter does).
fn value(v: &dyn fmt::Debug, pretty: bool, level: usize) -> String {
    if pretty {
        format!("{v:#?}").replace('\n', &format!("\n{}", indent(level)))
    } else {
        format!("{v:?}")
    }
}

fn atom_text(atom: &SyntaxAtom, pretty: bool, i: usize) -> String {
    if pretty {
        let (a, b) = (indent(i + 4), indent(i + 8));
        format!(
            "Atom(\n{a}SyntaxAtom {{\n{b}info: {},\n{b}val: {},\n{a}}},\n{})",
            value(&atom.info, true, i + 8),
            value(&atom.val, true, i + 8),
            indent(i)
        )
    } else {
        format!(
            "Atom(SyntaxAtom {{ info: {:?}, val: {:?} }})",
            atom.info, atom.val
        )
    }
}

fn ident_text(ident: &SyntaxIdent, pretty: bool, i: usize) -> String {
    if pretty {
        let (a, b) = (indent(i + 4), indent(i + 8));
        format!(
            "Ident(\n{a}SyntaxIdent {{\n{b}info: {},\n{b}raw_val: {},\n{b}val: {},\n{b}preresolved: {},\n{a}}},\n{})",
            value(&ident.info, true, i + 8),
            value(&ident.raw_val, true, i + 8),
            value(&ident.val, true, i + 8),
            value(&ident.preresolved, true, i + 8),
            indent(i)
        )
    } else {
        format!(
            "Ident(SyntaxIdent {{ info: {:?}, raw_val: {:?}, val: {:?}, preresolved: {:?} }})",
            ident.info, ident.raw_val, ident.val, ident.preresolved
        )
    }
}

/// Writes `first` and everything below it with a work list (no recursion).
fn write_iterative(f: &mut fmt::Formatter<'_>, first: Task<'_>) -> fmt::Result {
    let pretty = f.alternate();
    let mut todo = vec![first];
    while let Some(task) = todo.pop() {
        match task {
            Task::Text(text) => f.write_str(&text)?,
            Task::Tree(stx, i) => match stx {
                Syntax::Missing => f.write_str("Missing")?,
                Syntax::Atom(atom) => f.write_str(&atom_text(atom, pretty, i))?,
                Syntax::Ident(ident) => f.write_str(&ident_text(ident, pretty, i))?,
                Syntax::Node(node) => {
                    if pretty {
                        f.write_str(&format!("Node(\n{}", indent(i + 4)))?;
                        todo.push(Task::Text(format!(",\n{})", indent(i))));
                        todo.push(Task::Body(node, i + 4));
                    } else {
                        f.write_str("Node(")?;
                        todo.push(Task::Text(")".to_owned()));
                        todo.push(Task::Body(node, i));
                    }
                }
            },
            Task::Body(node, j) => {
                if pretty {
                    let field = indent(j + 4);
                    f.write_str(&format!(
                        "SyntaxNode {{\n{field}info: {},\n{field}kind: {},\n{field}args: ",
                        value(&node.info, true, j + 4),
                        value(&node.kind, true, j + 4),
                    ))?;
                    if node.args.is_empty() {
                        f.write_str(&format!("[],\n{}}}", indent(j)))?;
                    } else {
                        f.write_str("[\n")?;
                        todo.push(Task::Text(format!("{field}],\n{}}}", indent(j))));
                        for child in node.args.iter().rev() {
                            todo.push(Task::Text(",\n".to_owned()));
                            todo.push(Task::Tree(child, j + 8));
                            todo.push(Task::Text(indent(j + 8)));
                        }
                    }
                } else {
                    f.write_str(&format!(
                        "SyntaxNode {{ info: {:?}, kind: {:?}, args: [",
                        node.info, node.kind
                    ))?;
                    todo.push(Task::Text("] }".to_owned()));
                    for (k, child) in node.args.iter().enumerate().rev() {
                        todo.push(Task::Tree(child, 0));
                        if k > 0 {
                            todo.push(Task::Text(", ".to_owned()));
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

/// What `#[derive(Debug)]` wrote, without recursion (a tree deeper than the stack allows a
/// recursive walk is printed too).
impl fmt::Debug for Syntax {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_iterative(f, Task::Tree(self, 0))
    }
}

/// What `#[derive(Debug)]` wrote, without recursion.
impl fmt::Debug for SyntaxNode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_iterative(f, Task::Body(self, 0))
    }
}

#[cfg(test)]
#[path = "walk_tests.rs"]
mod tests;
