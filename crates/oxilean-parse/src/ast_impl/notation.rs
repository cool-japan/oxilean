//! The tree node of a notation (D7): the definition it was parsed with and
//! the argument terms in source order.

use super::types::{Located, SurfaceExpr};
use crate::notation_system::{expand_notation, NotationItem, NotationRef};

/// An application of a notation, as the parser built it.
#[derive(Clone, Debug, PartialEq)]
pub struct NotationApp {
    /// The notation (a shared handle to its definition: the printer prints
    /// it back from its items, the elaborator expands it).
    pub def: NotationRef,
    /// The argument terms, in source order (one per placeholder).
    pub args: Vec<Located<SurfaceExpr>>,
}

impl NotationApp {
    /// The expansion with the arguments substituted for the placeholders
    /// (`a ∈ s` → `Membership.mem s a`). An error when the expansion does not
    /// parse as a term.
    pub fn expand(&self) -> Result<Located<SurfaceExpr>, String> {
        expand_notation(&self.def, &self.args)
    }
    /// The notation written back from its items: each atom in its main
    /// spelling, each argument as `arg` renders it. An atom keeps the spaces
    /// its spelling has around it (`" + "` → `a + b`, `"‖"` → `‖a‖`, as
    /// Lean's formatter does); a space is also put wherever two neighbours
    /// would otherwise fuse into one token (`- -b` rather than the comment
    /// `--b`, `s x` rather than the name `sx`).
    pub fn render(&self, mut arg: impl FnMut(&Located<SurfaceExpr>) -> String) -> String {
        let rendered: Result<String, std::convert::Infallible> = self.try_render(|a| Ok(arg(a)));
        match rendered {
            Ok(text) => text,
            Err(never) => match never {},
        }
    }

    /// [`NotationApp::render`] with a fallible argument printer.
    pub fn try_render<E>(
        &self,
        mut arg: impl FnMut(&Located<SurfaceExpr>) -> Result<String, E>,
    ) -> Result<String, E> {
        let mut out = String::new();
        let mut space_after = false;
        let mut args = self.args.iter();
        for item in &self.def.items {
            let (text, space_before, space_behind) = match item {
                NotationItem::Atom(atom) => {
                    let spelling = atom.texts.first().map_or(atom.spelling.as_str(), |main| {
                        if atom.spelling.trim() == main {
                            atom.spelling.as_str()
                        } else {
                            main.as_str()
                        }
                    });
                    (
                        spelling.trim().to_string(),
                        spelling.starts_with(char::is_whitespace),
                        spelling.ends_with(char::is_whitespace),
                    )
                }
                NotationItem::Term { .. } => match args.next() {
                    Some(a) => (arg(a)?, false, false),
                    None => continue,
                },
            };
            if let (Some(last), Some(first)) = (out.chars().next_back(), text.chars().next()) {
                if space_after || space_before || would_fuse(last, first) {
                    out.push(' ');
                }
            }
            out.push_str(&text);
            space_after = space_behind;
        }
        Ok(out)
    }
}

/// Whether the characters `a` and `b` written side by side could be read as
/// one token: two name characters, or two symbol characters.
fn would_fuse(a: char, b: char) -> bool {
    let name = |c: char| c.is_alphanumeric() || matches!(c, '_' | '\'' | '!' | '?');
    let symbol = |c: char| {
        !c.is_alphanumeric()
            && !c.is_whitespace()
            && !matches!(c, '(' | ')' | '[' | ']' | '{' | '}' | '"' | ',')
    };
    (name(a) && name(b)) || (symbol(a) && symbol(b))
}
