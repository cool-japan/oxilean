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
    in_: Name,
}

fn kinds() -> &'static Kinds {
    static CELL: OnceLock<Kinds> = OnceLock::new();
    CELL.get_or_init(|| Kinds {
        namespace: Name::dotted("Lean.Parser.Command.namespace"),
        section: Name::dotted("Lean.Parser.Command.section"),
        end: Name::dotted("Lean.Parser.Command.end"),
        variable: Name::dotted("Lean.Parser.Command.variable"),
        in_: Name::dotted("Lean.Parser.Command.in"),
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

/// The section variables of one scope (step S4m, entry 2; finding F2 of the final check of
/// S4l): their names, and whether the text leaves a use of them open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScopeVars {
    /// Whether the scope has variables at all.
    pub any: bool,
    /// The names of the variables (`variable (x y : T) {α : Type} [inst : C]`), macro scopes
    /// erased; a binder update `variable (x)` names `x` again.
    pub names: Vec<Name>,
    /// Whether an instance-implicit variable is in scope (`[C]`, `[inst : C]`): instance
    /// synthesis can use it without its name appearing in the text.
    pub inst_implicit: bool,
    /// Whether a binder of a `variable` command could not be read by name (an anonymous `_`,
    /// a binder kind the port does not know): any declaration may use it.
    pub unreadable: bool,
    /// The first variable that may be a LOCAL INSTANCE (step S4n, channel I of
    /// [`crate::frontend::plain`]): Lean makes every local whose type `isClass?` answers a
    /// local instance, whatever its binder (`withNewFVar`, `Lean/Meta/Basic.lean:2037-2041`).
    /// `None` only when every variable's written type is shown to be no class
    /// ([`type_is_no_class`]); an instance-implicit binder always is one.
    pub local_instance: Option<String>,
}

/// Whether the written type `ty` is certainly no class, by `isClassQuick?`
/// (`Lean/Meta/Basic.lean:1610-1632`) on what the text fixes without elaborating: `.sort`
/// (`Type`, `Type u`, `Sort u`, `Prop`) is `.none`; `.forallE` (an arrow, a dependent arrow,
/// `∀`) is its body's answer; a type headed by an earlier variable (`.fvar`, alone or applied)
/// is `.none`. A constant head needs `isClass` of the environment, which the port does not
/// have: not shown (`false`), as is every other form (a parenthesis is read through).
pub fn type_is_no_class(ty: &Syntax, earlier: &[Name]) -> bool {
    let kind = ty.get_kind().to_string();
    match kind.as_str() {
        "Lean.Parser.Term.type" | "Lean.Parser.Term.sort" | "Lean.Parser.Term.prop" => true,
        "Lean.Parser.Term.arrow" => type_is_no_class(ty.get_arg(2), earlier),
        "Lean.Parser.Term.depArrow" | "Lean.Parser.Term.forall" => {
            let n = ty.get_num_args();
            type_is_no_class(ty.get_arg(n.saturating_sub(1)), earlier)
        }
        "Lean.Parser.Term.paren" => type_is_no_class(ty.get_arg(1), earlier),
        "Lean.Parser.Term.app" => is_variable(ty.get_arg(0), earlier),
        _ => is_variable(ty, earlier),
    }
}

/// An atomic identifier that names an earlier variable (a local wins over a global).
fn is_variable(id: &Syntax, earlier: &[Name]) -> bool {
    if !id.is_ident() {
        return false;
    }
    let n = id.get_id().erase_macro_scopes();
    n.is_atomic() && earlier.contains(&n)
}

impl ScopeVars {
    /// Adds the binders of a `variable` command (`optional visibility >> "variable" >> many1
    /// bracketedBinder`, `Lean/Parser/Command.lean:523-524`: the binders are its last argument;
    /// the binder kinds of `Lean/Parser/Term.lean`).
    fn add_variable(&mut self, stx: &Syntax) {
        self.any = true;
        let binders = stx.get_arg(stx.get_num_args().saturating_sub(1));
        for binder in binders.get_args() {
            let kind = binder.get_kind().to_string();
            let idents: Vec<&Syntax> = match kind.as_str() {
                "Lean.Parser.Term.explicitBinder"
                | "Lean.Parser.Term.implicitBinder"
                | "Lean.Parser.Term.strictImplicitBinder" => {
                    let ids: Vec<&Syntax> = binder.get_arg(1).get_args().iter().collect();
                    // `binderType := optional (" : " termParser)`: without a written type a
                    // NEW variable gets a metavariable type (not shown), a binder update of an
                    // existing one keeps its type (`variable (x)`).
                    let ty = binder.get_arg(2);
                    let no_class = if ty.get_num_args() == 2 {
                        type_is_no_class(ty.get_arg(1), &self.names)
                    } else {
                        ids.iter().all(|id| {
                            id.is_ident() && self.names.contains(&id.get_id().erase_macro_scopes())
                        })
                    };
                    if !no_class && self.local_instance.is_none() {
                        self.local_instance = Some(
                            ids.first()
                                .filter(|id| id.is_ident())
                                .map_or_else(|| "_".to_owned(), |id| id.get_id().to_string()),
                        );
                    }
                    ids
                }
                "Lean.Parser.Term.instBinder" => {
                    self.inst_implicit = true;
                    if self.local_instance.is_none() {
                        self.local_instance = Some(
                            binder
                                .get_arg(1)
                                .get_args()
                                .first()
                                .filter(|id| id.is_ident())
                                .map_or_else(
                                    || "[anonymous instance]".to_owned(),
                                    |id| id.get_id().to_string(),
                                ),
                        );
                    }
                    // `optIdent := (ident " : ")?`: an anonymous instance has no name to read,
                    // and is used through synthesis only (`inst_implicit` covers it).
                    binder.get_arg(1).get_args().first().into_iter().collect()
                }
                _ => {
                    self.unreadable = true;
                    Vec::new()
                }
            };
            for id in idents {
                if id.is_ident() {
                    let name = id.get_id().erase_macro_scopes();
                    if !self.names.contains(&name) {
                        self.names.push(name);
                    }
                } else {
                    self.unreadable = true;
                }
            }
        }
    }
}

/// **The section variables of the scope stack.**
#[derive(Clone, Debug)]
pub struct SectionVars {
    /// Per scope, innermost last: its variables (a new scope starts with those of the one it
    /// is in).
    stack: Vec<ScopeVars>,
}

impl Default for SectionVars {
    fn default() -> SectionVars {
        SectionVars::new()
    }
}

impl SectionVars {
    /// The scope of a file's first command (no variables).
    pub fn new() -> SectionVars {
        SectionVars {
            stack: vec![ScopeVars::default()],
        }
    }

    /// Whether the innermost scope has variables.
    pub fn in_scope(&self) -> bool {
        self.stack.last().is_some_and(|v| v.any)
    }

    /// The variables of the innermost scope.
    pub fn innermost(&self) -> ScopeVars {
        self.stack.last().cloned().unwrap_or_default()
    }

    fn push(&mut self, n: usize) {
        let inherited = self.innermost();
        for _ in 0..n {
            self.stack.push(inherited.clone());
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
                top.add_variable(stx);
            }
        }
    }

    /// The variables in scope at the innermost command of `stx`: `C₁ in C₂` elaborates `C₂`
    /// in `section C₁ … end` (`expandInCmd`, `Lean/Elab/BuiltinCommand.lean:545-566`), so the
    /// variables of a `variable … in` prefix are in scope there.
    pub fn at_innermost(&self, stx: &Syntax) -> ScopeVars {
        let mut vars = self.clone();
        let mut cur = stx;
        while cur.is_of_kind(&kinds().in_) {
            vars.push(1);
            vars.apply(cur.get_arg(0));
            cur = cur.get_arg(2);
        }
        vars.innermost()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(kind: &str, args: Vec<Syntax>) -> Syntax {
        Syntax::mk_node(Name::dotted(kind), args)
    }

    /// The names and kinds of the binders of `variable (x y : T) [inst : C] {α} [D]` (step
    /// S4m, entry 2), and a `variable … in` prefix seen at the inner command.
    #[test]
    fn variable_names_are_read() {
        let ident = |s: &str| Syntax::mk_ident(Name::dotted(s));
        let binder = |kind: &str, ids: Vec<Syntax>| {
            node(
                kind,
                vec![
                    Syntax::mk_atom("("),
                    Syntax::mk_null_node(ids),
                    Syntax::mk_null_node(Vec::new()),
                ],
            )
        };
        let inst = |id: Option<&str>| {
            node(
                "Lean.Parser.Term.instBinder",
                vec![
                    Syntax::mk_atom("["),
                    Syntax::mk_null_node(id.map(ident).into_iter().collect()),
                    ident("C"),
                ],
            )
        };
        let variable = |binders: Vec<Syntax>| {
            node(
                "Lean.Parser.Command.variable",
                vec![
                    Syntax::mk_null_node(Vec::new()),
                    Syntax::mk_atom("variable"),
                    Syntax::mk_null_node(binders),
                ],
            )
        };
        let mut v = SectionVars::new();
        v.apply(&variable(vec![
            binder(
                "Lean.Parser.Term.explicitBinder",
                vec![ident("x"), ident("y")],
            ),
            inst(Some("inst")),
            binder("Lean.Parser.Term.implicitBinder", vec![ident("α")]),
        ]));
        let top = v.innermost();
        assert!(top.any && top.inst_implicit && !top.unreadable);
        assert_eq!(
            top.names,
            vec![
                Name::dotted("x"),
                Name::dotted("y"),
                Name::dotted("inst"),
                Name::dotted("α")
            ]
        );
        let mut w = SectionVars::new();
        w.apply(&variable(vec![binder(
            "Lean.Parser.Term.explicitBinder",
            vec![node("Lean.Parser.Term.hole", vec![Syntax::mk_atom("_")])],
        )]));
        assert!(
            w.innermost().unreadable,
            "an anonymous binder cannot be read by name"
        );
        let def = node("Lean.Parser.Command.declaration", Vec::new());
        let in_cmd = node(
            "Lean.Parser.Command.in",
            vec![variable(vec![inst(None)]), Syntax::mk_atom("in"), def],
        );
        let at = SectionVars::new().at_innermost(&in_cmd);
        assert!(at.any && at.inst_implicit && at.names.is_empty());
        assert!(!SectionVars::new().in_scope(), "the prefix does not stay");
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
