//! Lean's syntax trees (`Lean.Syntax`) and the operations the parser performs on them.
//!
//! A [`Syntax`] is one of
//!
//! * `missing`: a hole left by a parse error;
//! * `node info kind args`: an inner node; its kind is a [`Name`];
//! * `atom info val`: a keyword, a symbol, or the text of a literal;
//! * `ident info rawVal val preresolved`: an identifier, with its source text and its name.
//!
//! # Representation
//!
//! The payload of every constructor is behind an `Arc`: cloning a tree is one reference-count
//! increment whatever its size, subtrees are shared between the syntax stack, the parser cache,
//! the token cache, choice nodes and the result, and a tree can be sent to another thread. Trees
//! are immutable; the "setters" of Lean (`setTailInfo`, `setArg`, …) return new trees that share
//! everything they did not change, as they do in Lean.
//!
//! Positions are UTF-8 byte offsets ([`BytePos`]); a tree does not contain its source text. The
//! text of an atom and the raw text of an identifier are stored in the tree, so a tree can be
//! printed in canonical form without the source.
//!
//! # Equality
//!
//! `Syntax` deliberately has **no `==`**. Lean has two equalities and the wrong one is easy to
//! pick silently: Lean's `==` on syntax is [`Syntax::struct_eq`], which ignores source
//! information (this is the one the parser's error merging uses), while [`Syntax::eq_with_info`]
//! also compares positions. Call the one you mean.
//!
//! # What is here and what is not
//!
//! Ported here (each item names its Lean definition): construction (`mkNode`, `mkNullNode`,
//! `mkAtom`, `mkLit`, …), kinds and pseudo-kinds, arguments, first and last position, head and
//! tail information and their setters, trailing whitespace, antiquotation recognisers, `reprint`,
//! `updateLeading`, the two equalities, the walks that rebuild a tree's source information for the
//! hand-written parsers (`alignSyntax`, `extendLastTrailing`, `setStartLeading`:
//! [`Syntax::map_infos`], [`Syntax::map_last_info`], [`Syntax::map_head_info`]; W10), the syntax
//! stack ([`SyntaxStack`]), and the decoders of
//! literal values ([`lit`]: `isNatLit?`, `isStrLit?`, `decodeStrLit`, … ported once for every
//! user: the options of the context tracker, the syntax commands; W9 instrument 2, K3). The
//! canonical text form is [`crate::canon`].

mod info;
pub mod lit;
mod ops;
mod stack;
mod walk;

#[cfg(test)]
mod tests;

pub use info::{BytePos, SourceInfo, Span, SyntaxRange};
pub use ops::TopDown;
pub use stack::SyntaxStack;

use crate::name::Name;
use std::sync::Arc;

/// The kind of a syntax node (`Lean.SyntaxNodeKind`): a name. By convention the name of the
/// parser that produces the node; some kinds belong to the parsing machinery ([`kinds`]).
pub type SyntaxNodeKind = Name;

/// `Lean.Syntax`. See the [module documentation](self).
///
/// `Debug` is written by hand without recursion (`walk`, W10 step S0b); its text is the one
/// `#[derive(Debug)]` gave.
#[derive(Clone, Default)]
pub enum Syntax {
    /// `Syntax.missing`: a part of the tree that is missing because of a parse error. Also the
    /// result of asking for an argument that does not exist.
    #[default]
    Missing,
    /// `Syntax.node info kind args`.
    Node(Arc<SyntaxNode>),
    /// `Syntax.atom info val`.
    Atom(Arc<SyntaxAtom>),
    /// `Syntax.ident info rawVal val preresolved`.
    Ident(Arc<SyntaxIdent>),
}

/// The fields of `Syntax.node`. `Debug` is written by hand without recursion (as for
/// [`Syntax`]).
#[derive(Clone)]
pub struct SyntaxNode {
    /// Source information; [`SourceInfo::None`] on every node the parser builds.
    pub info: SourceInfo,
    /// The kind of the node.
    pub kind: SyntaxNodeKind,
    /// The children.
    pub args: Vec<Syntax>,
}

/// Dropping a node does not recurse (the W9 gatekeeper's fix GK-4): the children of every node
/// this drop owns alone are moved to a work list first, so a tree as deep as a long
/// left-associated chain is freed in a loop. A child another tree still shares keeps its
/// children (only its count goes down).
impl Drop for SyntaxNode {
    fn drop(&mut self) {
        let mut todo: Vec<Syntax> = std::mem::take(&mut self.args);
        while let Some(stx) = todo.pop() {
            if let Syntax::Node(mut node) = stx {
                if let Some(owned) = Arc::get_mut(&mut node) {
                    todo.append(&mut owned.args);
                }
            }
        }
    }
}

/// The fields of `Syntax.atom`.
#[derive(Clone, Debug)]
pub struct SyntaxAtom {
    /// Source information of the token.
    pub info: SourceInfo,
    /// The text of the atom: the token as it stands in the token table (for a symbol declared
    /// as `" + "` the atom is `+`), or the source text of a literal.
    pub val: Box<str>,
}

/// The fields of `Syntax.ident`.
#[derive(Clone, Debug)]
pub struct SyntaxIdent {
    /// Source information of the token.
    pub info: SourceInfo,
    /// The identifier as written in the source (`rawVal`), including `«»`. Empty for the
    /// identifier inside a `hygieneInfo` node, which consumes no input.
    pub raw_val: Box<str>,
    /// The name the text denotes (`val`), possibly with macro scopes.
    pub val: Name,
    /// Bindings recorded by a quotation (`preresolved`); empty on identifiers from the parser.
    pub preresolved: Vec<Preresolved>,
}

/// `Lean.Syntax.Preresolved`: a possible binding of an identifier at the place it was quoted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Preresolved {
    /// `Preresolved.namespace ns`: a potential namespace reference.
    Namespace(Name),
    /// `Preresolved.decl n fields`: a potential global constant, with field accesses.
    Decl(Name, Vec<String>),
}

/// The kinds that belong to the parsing machinery (`Init/Prelude.lean`, "Builtin kinds").
///
/// Each function returns a reference to one shared name, so comparing a node's kind with it is a
/// pointer or hash comparison.
pub mod kinds {
    use crate::name::Name;
    use std::sync::OnceLock;

    macro_rules! builtin_kind {
        ($(#[$doc:meta])* $fn_name:ident, $text:literal) => {
            $(#[$doc])*
            pub fn $fn_name() -> &'static Name {
                static CELL: OnceLock<Name> = OnceLock::new();
                CELL.get_or_init(|| Name::mk_simple($text))
            }
        };
    }

    builtin_kind!(
        /// `choiceKind` (`` `choice ``): an ambiguous parse; the children are the alternatives.
        choice, "choice");
    builtin_kind!(
        /// `nullKind` (`` `null ``): the node of repetitions and options; the empty null node is
        /// "nothing there".
        null, "null");
    builtin_kind!(
        /// `groupKind` (`` `group ``): the node of `group(p)`.
        group, "group");
    builtin_kind!(
        /// `identKind` (`` `ident ``): the pseudo-kind of identifiers.
        ident, "ident");
    builtin_kind!(
        /// `strLitKind` (`` `str ``).
        str_lit, "str");
    builtin_kind!(
        /// `charLitKind` (`` `char ``).
        char_lit, "char");
    builtin_kind!(
        /// `numLitKind` (`` `num ``).
        num_lit, "num");
    builtin_kind!(
        /// `hexnumKind` (`` `hexnum ``).
        hexnum, "hexnum");
    builtin_kind!(
        /// `scientificLitKind` (`` `scientific ``).
        scientific_lit, "scientific");
    builtin_kind!(
        /// `nameLitKind` (`` `name ``).
        name_lit, "name");
    builtin_kind!(
        /// `fieldIdxKind` (`` `fieldIdx ``).
        field_idx, "fieldIdx");
    builtin_kind!(
        /// `hygieneInfoKind` (`` `hygieneInfo ``): the node of the `hygieneInfo` parser, which
        /// holds one identifier with empty text.
        hygiene_info, "hygieneInfo");
    builtin_kind!(
        /// `interpolatedStrLitKind` (`` `interpolatedStrLitKind ``).
        interpolated_str_lit, "interpolatedStrLitKind");
    builtin_kind!(
        /// `interpolatedStrKind` (`` `interpolatedStrKind ``).
        interpolated_str, "interpolatedStrKind");
    builtin_kind!(
        /// The pseudo-kind `` `missing `` of `Syntax.missing` (`Syntax.getKind`).
        missing, "missing");
}

static MISSING: Syntax = Syntax::Missing;
static ANONYMOUS: Name = Name::anonymous();

impl Syntax {
    /// `Syntax.node info kind args`.
    pub fn node(info: SourceInfo, kind: SyntaxNodeKind, args: Vec<Syntax>) -> Syntax {
        Syntax::Node(Arc::new(SyntaxNode { info, kind, args }))
    }

    /// `Syntax.atom info val`.
    pub fn atom(info: SourceInfo, val: &str) -> Syntax {
        Syntax::Atom(Arc::new(SyntaxAtom {
            info,
            val: val.into(),
        }))
    }

    /// `Syntax.ident info rawVal val preresolved`.
    pub fn ident(
        info: SourceInfo,
        raw_val: &str,
        val: Name,
        preresolved: Vec<Preresolved>,
    ) -> Syntax {
        Syntax::Ident(Arc::new(SyntaxIdent {
            info,
            raw_val: raw_val.into(),
            val,
            preresolved,
        }))
    }

    /// `Lean.mkNode k args`: a node without source information. This is what the parser builds.
    pub fn mk_node(kind: SyntaxNodeKind, args: Vec<Syntax>) -> Syntax {
        Syntax::node(SourceInfo::None, kind, args)
    }

    /// `Lean.mkNullNode args`: a null node without source information.
    pub fn mk_null_node(args: Vec<Syntax>) -> Syntax {
        Syntax::mk_node(kinds::null().clone(), args)
    }

    /// `Lean.mkGroupNode args`.
    pub fn mk_group_node(args: Vec<Syntax>) -> Syntax {
        Syntax::mk_node(kinds::group().clone(), args)
    }

    /// `Lean.mkOptionalNode arg`: the null node with `arg` as its only child, or the empty one.
    pub fn mk_optional_node(arg: Option<Syntax>) -> Syntax {
        Syntax::mk_null_node(arg.into_iter().collect())
    }

    /// `Lean.mkSepArray as sep`: the elements with `sep` between each two.
    pub fn mk_sep_array(elems: &[Syntax], sep: &Syntax) -> Vec<Syntax> {
        let mut out = Vec::with_capacity(elems.len() * 2);
        for (i, elem) in elems.iter().enumerate() {
            if i > 0 {
                out.push(sep.clone());
            }
            out.push(elem.clone());
        }
        out
    }

    /// `Lean.Syntax.mkSep a sep`: the null node of [`Syntax::mk_sep_array`].
    pub fn mk_sep(elems: &[Syntax], sep: &Syntax) -> Syntax {
        Syntax::mk_null_node(Syntax::mk_sep_array(elems, sep))
    }

    /// `Lean.mkAtom val`: an atom without source information.
    pub fn mk_atom(val: &str) -> Syntax {
        Syntax::atom(SourceInfo::None, val)
    }

    /// `Lean.mkAtomFrom src val canonical`: an atom with synthetic information spanning `src`.
    pub fn mk_atom_from(src: &Syntax, val: &str, canonical: bool) -> Syntax {
        Syntax::atom(SourceInfo::from_ref(src, canonical), val)
    }

    /// `Lean.mkIdent val`: an identifier without source information whose raw text is
    /// `toString val`.
    pub fn mk_ident(val: Name) -> Syntax {
        let raw = val.to_string();
        Syntax::ident(SourceInfo::None, &raw, val, Vec::new())
    }

    /// `Lean.mkIdentFrom src val canonical`.
    pub fn mk_ident_from(src: &Syntax, val: Name, canonical: bool) -> Syntax {
        let raw = val.to_string();
        Syntax::ident(SourceInfo::from_ref(src, canonical), &raw, val, Vec::new())
    }

    /// `Lean.Syntax.mkLit kind val info`: a literal: the node `kind` with the single atom `val`.
    pub fn mk_lit(kind: SyntaxNodeKind, val: &str, info: SourceInfo) -> Syntax {
        Syntax::mk_node(kind, vec![Syntax::atom(info, val)])
    }

    /// `Syntax.getKind`: the kind of a node, or the pseudo-kind of anything else: `` `missing ``,
    /// `` `ident ``, and for an atom the one-component name of its text. Builds a name for an
    /// atom; use [`Syntax::is_of_kind`] to test a kind.
    pub fn get_kind(&self) -> SyntaxNodeKind {
        match self {
            Syntax::Node(node) => node.kind.clone(),
            Syntax::Missing => kinds::missing().clone(),
            Syntax::Atom(atom) => Name::mk_simple(&atom.val),
            Syntax::Ident(_) => kinds::ident().clone(),
        }
    }

    /// `Syntax.isOfKind k`: [`Syntax::get_kind`] equals `kind` (no name is built).
    pub fn is_of_kind(&self, kind: &SyntaxNodeKind) -> bool {
        match self {
            Syntax::Node(node) => node.kind == *kind,
            Syntax::Missing => kinds::missing() == kind,
            Syntax::Atom(atom) => kind.eq_str(&atom.val),
            Syntax::Ident(_) => kinds::ident() == kind,
        }
    }

    /// `Syntax.setKind k`: a node with another kind; anything else unchanged.
    pub fn set_kind(&self, kind: SyntaxNodeKind) -> Syntax {
        match self {
            Syntax::Node(node) => Syntax::node(node.info, kind, node.args.clone()),
            other => other.clone(),
        }
    }

    /// `Syntax.getArgs`: the children of a node; empty for anything else.
    pub fn get_args(&self) -> &[Syntax] {
        match self {
            Syntax::Node(node) => &node.args,
            _ => &[],
        }
    }

    /// `Syntax.getNumArgs`.
    pub fn get_num_args(&self) -> usize {
        self.get_args().len()
    }

    /// `Syntax.getArg i`, Lean's `stx[i]`: the `i`-th child, or `missing` when there is none.
    pub fn get_arg(&self, i: usize) -> &Syntax {
        self.get_args().get(i).unwrap_or(&MISSING)
    }

    /// `Syntax.setArg i arg`: a node with its `i`-th child replaced; unchanged when there is no
    /// such child or the syntax is not a node.
    pub fn set_arg(&self, i: usize, arg: Syntax) -> Syntax {
        match self {
            Syntax::Node(node) if i < node.args.len() => {
                let mut args = node.args.clone();
                args[i] = arg;
                Syntax::node(node.info, node.kind.clone(), args)
            }
            other => other.clone(),
        }
    }

    /// `Syntax.setArgs args`: a node with other children; anything else unchanged.
    pub fn set_args(&self, args: Vec<Syntax>) -> Syntax {
        match self {
            Syntax::Node(node) => Syntax::node(node.info, node.kind.clone(), args),
            other => other.clone(),
        }
    }

    /// `Syntax.modifyArgs f`.
    pub fn modify_args(&self, f: impl FnOnce(&[Syntax]) -> Vec<Syntax>) -> Syntax {
        match self {
            Syntax::Node(node) => Syntax::node(node.info, node.kind.clone(), f(&node.args)),
            other => other.clone(),
        }
    }

    /// `Syntax.modifyArg i f`: applies `f` to the `i`-th child if it exists.
    pub fn modify_arg(&self, i: usize, f: impl FnOnce(&Syntax) -> Syntax) -> Syntax {
        match self.get_args().get(i) {
            Some(arg) => self.set_arg(i, f(arg)),
            None => self.clone(),
        }
    }

    /// `Syntax.getOptional?`: the content of an optional: the child of a null node with exactly
    /// one child.
    pub fn get_optional(&self) -> Option<&Syntax> {
        match self {
            Syntax::Node(node) if node.kind == *kinds::null() && node.args.len() == 1 => {
                node.args.first()
            }
            _ => None,
        }
    }

    /// `Syntax.isMissing`.
    pub fn is_missing(&self) -> bool {
        matches!(self, Syntax::Missing)
    }

    /// `Syntax.isIdent`.
    pub fn is_ident(&self) -> bool {
        matches!(self, Syntax::Ident(_))
    }

    /// `Syntax.isAtom`.
    pub fn is_atom(&self) -> bool {
        matches!(self, Syntax::Atom(_))
    }

    /// `Syntax.hasArgs`: a node with at least one child.
    pub fn has_args(&self) -> bool {
        !self.get_args().is_empty()
    }

    /// `Syntax.isNodeOf k n`: of kind `kind` with exactly `n` children.
    pub fn is_node_of(&self, kind: &SyntaxNodeKind, n: usize) -> bool {
        self.is_of_kind(kind) && self.get_num_args() == n
    }

    /// `Syntax.matchesNull n`: a null node with `n` children.
    pub fn matches_null(&self, n: usize) -> bool {
        self.is_node_of(kinds::null(), n)
    }

    /// `Syntax.isNone`: the empty null node, or `missing` (a missing part reads as "nothing").
    pub fn is_none(&self) -> bool {
        match self {
            Syntax::Node(node) => node.kind == *kinds::null() && node.args.is_empty(),
            Syntax::Missing => true,
            _ => false,
        }
    }

    /// `Syntax.getId`: the name of an identifier; the anonymous name for anything else.
    pub fn get_id(&self) -> &Name {
        match self {
            Syntax::Ident(ident) => &ident.val,
            _ => &ANONYMOUS,
        }
    }

    /// `Syntax.matchesIdent id`: an identifier whose name equals `id` up to macro scopes.
    pub fn matches_ident(&self, id: &Name) -> bool {
        self.is_ident() && self.get_id().erase_macro_scopes() == id.erase_macro_scopes()
    }

    /// `Syntax.getAtomVal`: the text of an atom; empty for anything else.
    pub fn get_atom_val(&self) -> &str {
        match self {
            Syntax::Atom(atom) => &atom.val,
            _ => "",
        }
    }

    /// `Syntax.setAtomVal v`: an atom with another text; anything else unchanged.
    pub fn set_atom_val(&self, val: &str) -> Syntax {
        match self {
            Syntax::Atom(atom) => Syntax::atom(atom.info, val),
            other => other.clone(),
        }
    }

    /// `Syntax.isLit? litKind`: the text of a literal: the atom of a node of kind `kind` that has
    /// exactly one child, an atom.
    pub fn is_lit(&self, kind: &SyntaxNodeKind) -> Option<&str> {
        match self {
            Syntax::Node(node) if node.kind == *kind && node.args.len() == 1 => match &node.args[0]
            {
                Syntax::Atom(atom) => Some(&atom.val),
                _ => None,
            },
            _ => None,
        }
    }

    /// `Syntax.matchesLit k val`: a node of kind `kind` whose first child is the atom `val`.
    pub fn matches_lit(&self, kind: &SyntaxNodeKind, val: &str) -> bool {
        match self {
            Syntax::Node(node) if node.kind == *kind => {
                matches!(node.args.first(), Some(Syntax::Atom(atom)) if &*atom.val == val)
            }
            _ => false,
        }
    }

    /// `Syntax.isToken token`: an atom whose text equals `token` after both are trimmed of
    /// spaces, tabs, carriage returns and newlines (Lean's `Char.isWhitespace`).
    pub fn is_token(&self, token: &str) -> bool {
        fn trim(s: &str) -> &str {
            s.trim_matches(|c| matches!(c, ' ' | '\t' | '\r' | '\n'))
        }
        match self {
            Syntax::Atom(atom) => trim(&atom.val) == trim(token),
            _ => false,
        }
    }

    /// `Syntax.getInfo?`: the source information stored at the root; `None` for `missing`.
    pub fn get_info(&self) -> Option<SourceInfo> {
        match self {
            Syntax::Atom(atom) => Some(atom.info),
            Syntax::Ident(ident) => Some(ident.info),
            Syntax::Node(node) => Some(node.info),
            Syntax::Missing => None,
        }
    }

    /// `Syntax.setInfo info`: the same syntax with `info` at its root.
    pub fn set_info(&self, info: SourceInfo) -> Syntax {
        match self {
            Syntax::Atom(atom) => Syntax::atom(info, &atom.val),
            Syntax::Ident(ident) => Syntax::ident(
                info,
                &ident.raw_val,
                ident.val.clone(),
                ident.preresolved.clone(),
            ),
            Syntax::Node(node) => Syntax::node(info, node.kind.clone(), node.args.clone()),
            Syntax::Missing => Syntax::Missing,
        }
    }
}
