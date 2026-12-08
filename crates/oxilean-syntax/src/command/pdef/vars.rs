//! **Section variables in scope** (task 4.5): what `leading_parser` needs to know about the
//! local context of the definition it stands in.
//!
//! `elabParserMacroAux` (`Lean/Elab/BuiltinNotation.lean`, lines 166-180) wraps the parser in
//! `withCache` only when the local context holds auxiliary declarations only. `runTermElabM`
//! (`Lean/Elab/Command.lean`, line 1071) elaborates every `variable` of the scope into that
//! local context before the definition, used or not. So a `leading_parser` definition inside a
//! section (or namespace) with a `variable` is not cached.
//!
//! The scopes (`Lean/Elab/BuiltinCommand.lean`, lines 48-80 and 100-150): `namespace A.B` and
//! `section A.B` push one scope per component, `section` one; a new scope starts with the
//! variables of the one it is in; `end` (`end A.B`) pops one scope (one per component); `variable`
//! adds to the innermost scope. `C₁ in C₂` elaborates `C₂` in `section C₁ … end`
//! ([`super::super::scope::ScopeEnv`] adds the variables of its prefixes).

use crate::name::Name;
use crate::syntax::Syntax;
use std::sync::OnceLock;

struct Kinds {
    namespace: Name,
    section: Name,
    end: Name,
    variable: Name,
}

fn kinds() -> &'static Kinds {
    static CELL: OnceLock<Kinds> = OnceLock::new();
    CELL.get_or_init(|| Kinds {
        namespace: Name::dotted("Lean.Parser.Command.namespace"),
        section: Name::dotted("Lean.Parser.Command.section"),
        end: Name::dotted("Lean.Parser.Command.end"),
        variable: Name::dotted("Lean.Parser.Command.variable"),
    })
}

/// Whether the command is a `variable` command.
pub fn declares_variables(stx: &Syntax) -> bool {
    stx.is_of_kind(&kinds().variable)
}

/// Whether the command kind is one [`SectionVars::apply`] reads (the caller reads the tree
/// of these commands only).
pub fn is_scope_kind(kind: &Name) -> bool {
    let k = kinds();
    kind == &k.namespace || kind == &k.section || kind == &k.end || kind == &k.variable
}

fn components(id: &Syntax) -> usize {
    if id.is_ident() {
        id.get_id().components().len().max(1)
    } else {
        1
    }
}

/// **The section variables of the scope stack.**
#[derive(Clone, Debug)]
pub struct SectionVars {
    /// Per scope, innermost last: whether it has variables.
    stack: Vec<bool>,
}

impl Default for SectionVars {
    fn default() -> SectionVars {
        SectionVars::new()
    }
}

impl SectionVars {
    /// The scope of a file's first command (no variables).
    pub fn new() -> SectionVars {
        SectionVars { stack: vec![false] }
    }

    /// Whether the innermost scope has variables.
    pub fn in_scope(&self) -> bool {
        self.stack.last().copied().unwrap_or(false)
    }

    fn push(&mut self, n: usize) {
        let inherited = self.in_scope();
        for _ in 0..n {
            self.stack.push(inherited);
        }
    }

    /// The scopes after the command (a command Lean rejects leaves them as they were: `end`
    /// with more scopes than open is an error).
    pub fn apply(&mut self, stx: &Syntax) {
        let k = kinds();
        if stx.is_of_kind(&k.namespace) {
            self.push(components(stx.get_arg(1)));
        } else if stx.is_of_kind(&k.section) {
            let n = match stx.get_arg(2).get_args().first() {
                Some(id) => components(id),
                None => 1,
            };
            self.push(n);
        } else if stx.is_of_kind(&k.end) {
            let n = match stx.get_arg(1).get_args().first() {
                Some(id) => components(id),
                None => 1,
            };
            if n < self.stack.len() {
                self.stack.truncate(self.stack.len() - n);
            }
        } else if stx.is_of_kind(&k.variable) {
            if let Some(top) = self.stack.last_mut() {
                *top = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(kind: &str, args: Vec<Syntax>) -> Syntax {
        Syntax::mk_node(Name::dotted(kind), args)
    }

    #[test]
    fn variables_live_until_their_scope_ends() {
        let mut v = SectionVars::new();
        let ns = node(
            "Lean.Parser.Command.namespace",
            vec![
                Syntax::mk_atom("namespace"),
                Syntax::mk_ident(Name::dotted("A.B")),
            ],
        );
        v.apply(&ns);
        assert!(!v.in_scope());
        v.apply(&node("Lean.Parser.Command.variable", Vec::new()));
        assert!(v.in_scope());
        let sec = node(
            "Lean.Parser.Command.section",
            vec![
                node("Lean.Parser.Command.sectionHeader", Vec::new()),
                Syntax::mk_atom("section"),
                Syntax::mk_null_node(Vec::new()),
            ],
        );
        v.apply(&sec);
        assert!(v.in_scope(), "a new scope inherits the variables");
        let end = |id: Option<&str>| {
            node(
                "Lean.Parser.Command.end",
                vec![
                    Syntax::mk_atom("end"),
                    Syntax::mk_null_node(
                        id.map(|s| Syntax::mk_ident(Name::dotted(s)))
                            .into_iter()
                            .collect(),
                    ),
                ],
            )
        };
        v.apply(&end(None));
        assert!(v.in_scope());
        v.apply(&end(Some("A.B")));
        assert!(
            !v.in_scope(),
            "`end A.B` pops both scopes of `namespace A.B`"
        );
    }
}
