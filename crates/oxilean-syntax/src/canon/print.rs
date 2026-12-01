//! The printer: [`Syntax`] to canonical tree text, a port of `canonGo` of the gold producer
//! (`gold-tools-v2/Main.lean`, the section "Canonical bracket form").
//!
//! | tree | text | Lean |
//! |---|---|---|
//! | `missing` | `<missing>` | `canonGo`, first case |
//! | atom | its text in `"…"`, only `\` and `"` escaped with `\` | `quoteAtom` |
//! | identifier | raw text, or `Name.toString val` when the raw text is empty | `identText` |
//! | node of `nullKind` | `[` children separated by one space `]` | `canonGo`, `k == nullKind` |
//! | other node | `(` kind, then ` ` and a child for each child, `)` | `canonGo`, last case |
//!
//! Source information is not printed: two trees that differ only in positions print the same
//! text (except with body elision, which prints positions; see [`PrintOptions`]).
//!
//! The printer walks the tree with an explicit stack, so the depth of a tree is limited by memory
//! only, not by the call stack.

use super::names::ident_text;
use crate::name::{Name, NameView};
use crate::syntax::{kinds, Syntax, SyntaxNode};
use std::sync::OnceLock;

/// Options of the gold producer's printer (`Cfg.elideBody`, `Cfg.elideBy`).
///
/// The full gold dump (`gold-full`) was written with both switched off ([`PrintOptions::FULL`]);
/// the first dump (`gold`) with both on. With elision, a node of one of the elided kinds outside
/// a syntax quotation is printed as `(BODY s e)` or `(BY s e)`, `s` and `e` being the byte
/// offsets of `getPos?` and `getTailPos?`, or `?` when there is none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PrintOptions {
    /// Replace declaration values (`bodyKinds`) by `(BODY s e)`.
    pub elide_body: bool,
    /// Replace tactic blocks (`byKinds`) by `(BY s e)`.
    pub elide_by: bool,
}

impl PrintOptions {
    /// Nothing elided: the format of `gold-full` (`--no-elide-body --no-elide-by`).
    pub const FULL: PrintOptions = PrintOptions {
        elide_body: false,
        elide_by: false,
    };
    /// Both elisions: the format of the first dump `gold` (the producer's defaults).
    pub const ELIDED: PrintOptions = PrintOptions {
        elide_body: true,
        elide_by: true,
    };
}

fn name_list(cell: &'static OnceLock<Vec<Name>>, texts: &[&str]) -> &'static [Name] {
    cell.get_or_init(|| texts.iter().map(|t| Name::dotted(t)).collect())
}

/// `bodyKinds` of the producer.
fn body_kinds() -> &'static [Name] {
    static CELL: OnceLock<Vec<Name>> = OnceLock::new();
    name_list(
        &CELL,
        &[
            "Lean.Parser.Command.declValSimple",
            "Lean.Parser.Command.declValEqns",
            "Lean.Parser.Command.whereStructInst",
            "Lean.Parser.Command.contractDeclVal",
        ],
    )
}

/// `byKinds` of the producer.
fn by_kinds() -> &'static [Name] {
    static CELL: OnceLock<Vec<Name>> = OnceLock::new();
    name_list(
        &CELL,
        &[
            "Lean.Parser.Term.byTactic",
            "Lean.Parser.Term.byTactic'",
            "Lean.Parser.Tactic.tacticSeq",
        ],
    )
}

/// `isQuotKind` of the producer: the last component is a string that contains `quot` after
/// `String.toLower` (which maps only `A`–`Z`).
pub fn is_quot_kind(kind: &Name) -> bool {
    match kind.view() {
        NameView::Str(_, s) => s.to_ascii_lowercase().contains("quot"),
        _ => false,
    }
}

/// `quoteAtom`: appends the atom text in double quotes, escaping only `\` and `"`.
pub fn push_atom(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            _ => out.push(c),
        }
    }
    out.push('"');
}

/// `posStr`: a byte offset, or `?`.
fn push_pos(out: &mut String, pos: Option<crate::syntax::BytePos>) {
    match pos {
        Some(p) => out.push_str(&p.byte_idx().to_string()),
        None => out.push('?'),
    }
}

/// One open node on the printer's stack.
struct Open<'a> {
    node: &'a SyntaxNode,
    next: usize,
    null: bool,
    in_quot: bool,
}

/// Prints `stx` in canonical form ([`PrintOptions::FULL`], the format of `gold-full`).
pub fn print(stx: &Syntax) -> String {
    print_with(stx, PrintOptions::FULL)
}

/// Prints `stx` in canonical form with the given options.
pub fn print_with(stx: &Syntax, options: PrintOptions) -> String {
    let mut out = String::new();
    print_into(&mut out, stx, options);
    out
}

/// Appends the canonical form of `stx` to `out` (`canonGo cfg false acc stx`).
pub fn print_into(out: &mut String, stx: &Syntax, options: PrintOptions) {
    let mut stack: Vec<Open<'_>> = Vec::new();
    let mut current = Some((stx, false));
    loop {
        if let Some((tree, in_quot)) = current.take() {
            match tree {
                Syntax::Missing => out.push_str("<missing>"),
                Syntax::Atom(atom) => push_atom(out, &atom.val),
                Syntax::Ident(ident) => out.push_str(&ident_text(&ident.raw_val, &ident.val)),
                Syntax::Node(node) => {
                    let elide_as = if in_quot {
                        None
                    } else if options.elide_body && body_kinds().contains(&node.kind) {
                        Some("(BODY ")
                    } else if options.elide_by && by_kinds().contains(&node.kind) {
                        Some("(BY ")
                    } else {
                        None
                    };
                    if let Some(head) = elide_as {
                        out.push_str(head);
                        push_pos(out, tree.get_pos(false));
                        out.push(' ');
                        push_pos(out, tree.get_tail_pos(false));
                        out.push(')');
                    } else {
                        let null = node.kind == *kinds::null();
                        if null {
                            out.push('[');
                        } else {
                            out.push('(');
                            out.push_str(&node.kind.to_string());
                        }
                        stack.push(Open {
                            node,
                            next: 0,
                            null,
                            in_quot: in_quot || is_quot_kind(&node.kind),
                        });
                    }
                }
            }
        }
        // Continue with the next child of the innermost open node, or close it.
        let Some(top) = stack.last_mut() else {
            return;
        };
        match top.node.args.get(top.next) {
            Some(child) => {
                if !top.null || top.next > 0 {
                    out.push(' ');
                }
                top.next += 1;
                current = Some((child, top.in_quot));
            }
            None => {
                out.push(if top.null { ']' } else { ')' });
                stack.pop();
            }
        }
    }
}
