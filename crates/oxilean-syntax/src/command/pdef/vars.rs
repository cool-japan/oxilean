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
//!
//! **Two ways to move the stack.** The command pass reads a command's text
//! ([`SectionVars::apply`], [`SectionVars::at_innermost`]). The frontend's driver moves it by
//! the scope operations of the elaboration (step S4w, part B, rule G2-2:
//! [`SectionVars::push_one`], [`SectionVars::pop_one`], [`SectionVars::add_at_top`]): a scope
//! command or a `variable` that a macro of the file makes has no text of its own kind to read.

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
    /// ([`type_is_no_class`]); an instance-implicit binder always is one. This is the answer
    /// of the text alone; [`ScopeVars::classified`] narrows it at the consuming command with
    /// the class table (step S4p, entry 2).
    pub local_instance: Option<String>,
    /// Per variable binder in order (step S4p, entry 2): its name (as `local_instance` names
    /// it) and what its written type shows about `isClass?`.
    pub classes: Vec<(String, VarClass)>,
}

/// What the written type of a section variable shows about `isClass?` (step S4p, entry 2).
///
/// Lean makes a local a local instance when `isClass?` answers (`withNewFVar`,
/// `Lean/Meta/Basic.lean:2037-2041`), and elaborates the scope's variables again at every
/// command (`runTermElabM`, `Lean/Elab/Command.lean:1065-1092`), in that command's scope and
/// environment: the answer for a constant head belongs to the consuming command
/// ([`ScopeVars::classified`]), not to the `variable` command (real Lean on
/// `handover/w11-s4p-work/probes/entry2/SvLocal.lean`, section I: `attribute [class]` given
/// after the `variable` command makes the variable a local instance at the later commands).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum VarClass {
    /// Shown to be no class by the text alone ([`type_is_no_class`]; a binder update without
    /// a type keeps the type of the variable it updates).
    NoClass,
    /// An instance-implicit binder: a local instance whatever its type.
    Instance,
    /// The written type's head (after binders and parentheses, the function of an
    /// application) is this global identifier: decided at the consuming command by what the
    /// identifier resolves to.
    Head(Name),
    /// Not shown (no written type for a new variable, another form at the head, an identifier a
    /// macro's template wrote: it denotes what it denoted where the macro is defined, which is
    /// not recorded for this place; step S4w, part B, entry S4w-81).
    Unknown,
}

/// The global identifier at the head of a written type, as `isClassQuick?`
/// (`Lean/Meta/Basic.lean:1610-1632`) reaches it: the body of a function type (`.forallE`),
/// through parentheses, the function of an application (`.app`); `None` for an earlier
/// variable (`.fvar`: `type_is_no_class` answers that) and for every other form (the wide
/// side: notation, `@c`, a universe-instantiated constant, a type ascription) and for an
/// identifier with macro scopes ([`VarClass::Unknown`]).
///
/// ```
/// use oxilean_syntax::command::pdef::vars::type_head;
/// use oxilean_syntax::name::Name;
/// use oxilean_syntax::syntax::Syntax;
/// let nat = Syntax::mk_ident(Name::dotted("Nat"));
/// assert_eq!(type_head(&nat, &[]), Some(Name::dotted("Nat")));
/// // An earlier variable of that name is a local, not the global constant.
/// assert_eq!(type_head(&nat, &[Name::dotted("Nat")]), None);
/// ```
pub fn type_head(ty: &Syntax, earlier: &[Name]) -> Option<Name> {
    let kind = ty.get_kind().to_string();
    match kind.as_str() {
        "Lean.Parser.Term.arrow" => type_head(ty.get_arg(2), earlier),
        "Lean.Parser.Term.depArrow" | "Lean.Parser.Term.forall" => {
            let n = ty.get_num_args();
            type_head(ty.get_arg(n.saturating_sub(1)), earlier)
        }
        "Lean.Parser.Term.paren" => type_head(ty.get_arg(1), earlier),
        "Lean.Parser.Term.app" => type_head(ty.get_arg(0), earlier),
        _ => {
            if !ty.is_ident() || scopes_count(ty) {
                return None;
            }
            let id = ty.get_id().erase_macro_scopes();
            // A local wins over a global, also as the head of a dotted identifier (`x.T` is a
            // projection of the variable `x`).
            let first = id.components().first().cloned();
            let local = earlier
                .iter()
                .any(|l| l.components().len() == 1 && l.components().first() == first.as_ref());
            (!local).then_some(id)
        }
    }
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

/// Whether the identifier `id` has macro scopes: then neither a variable of the scope, whose name
/// is kept without them, nor a constant found by the name alone is what it denotes.
fn scopes_count(id: &Syntax) -> bool {
    #[cfg(feature = "instrument-faults")]
    {
        use crate::command::cmd_macro::planted;
        if planted::is(planted::Fault::TemplateNamesAtTheUse) {
            return false;
        }
    }
    id.get_id().has_macro_scopes()
}

/// An atomic identifier that names an earlier variable (a local wins over a global).
fn is_variable(id: &Syntax, earlier: &[Name]) -> bool {
    if !id.is_ident() || scopes_count(id) {
        return false;
    }
    let n = id.get_id().erase_macro_scopes();
    n.is_atomic() && earlier.contains(&n)
}

impl ScopeVars {
    /// The variables the command `stx` adds to a scope without any (`variable`; none for any
    /// other command).
    pub fn of_command(stx: &Syntax) -> ScopeVars {
        let mut vars = SectionVars::new();
        vars.add_at_top(stx);
        vars.innermost()
    }

    /// Whether the identifier `name` may name one of the variables, whole or with a field access
    /// (`resolveLocalName`, `Lean/ResolveName.lean`, line 477). Wider than Lean: a binder that is
    /// not read may have any name, and the names are compared without macro scopes.
    ///
    /// ```
    /// use oxilean_syntax::command::pdef::vars::ScopeVars;
    /// use oxilean_syntax::name::Name;
    /// let mut vars = ScopeVars::default();
    /// assert!(!vars.may_name(&Name::dotted("n")));
    /// (vars.any, vars.names) = (true, vec![Name::dotted("n")]);
    /// assert!(vars.may_name(&Name::dotted("n")) && vars.may_name(&Name::dotted("n.succ")));
    /// assert!(!vars.may_name(&Name::dotted("N.n")));
    /// vars.unreadable = true; // `variable (_ : Nat)`
    /// assert!(vars.may_name(&Name::dotted("N.n")));
    /// ```
    pub fn may_name(&self, name: &Name) -> bool {
        self.any && (self.unreadable || self.names.iter().any(|v| v.is_prefix_of(name)))
    }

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
                            id.is_ident()
                                && !scopes_count(id)
                                && self.names.contains(&id.get_id().erase_macro_scopes())
                        })
                    };
                    let shown = ids
                        .first()
                        .filter(|id| id.is_ident())
                        .map_or_else(|| "_".to_owned(), |id| id.get_id().to_string());
                    if !no_class && self.local_instance.is_none() {
                        self.local_instance = Some(shown.clone());
                    }
                    let class = if no_class {
                        VarClass::NoClass
                    } else if ty.get_num_args() == 2 {
                        type_head(ty.get_arg(1), &self.names)
                            .map_or(VarClass::Unknown, VarClass::Head)
                    } else {
                        VarClass::Unknown
                    };
                    self.classes.push((shown, class));
                    ids
                }
                "Lean.Parser.Term.instBinder" => {
                    self.inst_implicit = true;
                    let shown = binder
                        .get_arg(1)
                        .get_args()
                        .first()
                        .filter(|id| id.is_ident())
                        .map_or_else(
                            || "[anonymous instance]".to_owned(),
                            |id| id.get_id().to_string(),
                        );
                    if self.local_instance.is_none() {
                        self.local_instance = Some(shown.clone());
                    }
                    self.classes.push((shown, VarClass::Instance));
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

    /// The variables with `local_instance` decided at the consuming command (step S4p, entry
    /// 2): the first variable, in binder order, that is an instance-implicit binder, whose type
    /// the text does not show ([`VarClass::Unknown`]), or whose head identifier `no_class` does
    /// not show to be no class at this command ([`VarClass::Head`]). `no_class` answers for the
    /// identifier as written, in the consuming command's scope; `false` keeps the wide side.
    ///
    /// ```
    /// use oxilean_syntax::command::pdef::vars::{ScopeVars, VarClass};
    /// use oxilean_syntax::name::Name;
    /// // `variable (n : Nat)`: the text alone does not show `Nat` no class.
    /// let vars = ScopeVars {
    ///     any: true,
    ///     names: vec![Name::dotted("n")],
    ///     local_instance: Some("n".to_owned()),
    ///     classes: vec![("n".to_owned(), VarClass::Head(Name::dotted("Nat")))],
    ///     ..ScopeVars::default()
    /// };
    /// let nat_no_class = |h: &Name| *h == Name::dotted("Nat");
    /// assert_eq!(vars.classified(&nat_no_class).local_instance, None);
    /// assert_eq!(vars.classified(&|_| false).local_instance.as_deref(), Some("n"));
    /// ```
    pub fn classified(&self, no_class: &dyn Fn(&Name) -> bool) -> ScopeVars {
        let mut out = self.clone();
        out.local_instance = self
            .classes
            .iter()
            .find(|(_, c)| match c {
                VarClass::NoClass => false,
                VarClass::Head(h) => !no_class(h),
                VarClass::Instance | VarClass::Unknown => true,
            })
            .map(|(name, _)| name.clone());
        out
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

    /// `pushScope` (rule G2-2): one new scope, which starts with the variables of the one it
    /// is in.
    ///
    /// ```
    /// use oxilean_syntax::command::pdef::vars::SectionVars;
    /// let mut vars = SectionVars::new();
    /// vars.push_one();
    /// vars.pop_one();
    /// vars.pop_one(); // the outermost scope stays
    /// assert!(!vars.in_scope());
    /// ```
    pub fn push_one(&mut self) {
        self.push(1);
    }

    /// `popScope` (rule G2-2): the innermost scope ends with its variables; the outermost
    /// scope stays (`popScopes` never drops the last one).
    pub fn pop_one(&mut self) {
        if self.stack.len() > 1 {
            self.stack.pop();
        }
    }

    /// The binders of the `variable` command `stx` enter the innermost scope (rule G2-2: after
    /// the command's own handlers ran); any other command adds nothing.
    pub fn add_at_top(&mut self, stx: &Syntax) {
        if !stx.is_of_kind(&kinds().variable) {
            return;
        }
        if let Some(top) = self.stack.last_mut() {
            top.add_variable(stx);
        }
    }

    /// The scopes after the command, READ FROM ITS TEXT (a command Lean rejects leaves them as
    /// they were: `end` with more scopes than open is an error). The command pass moves its
    /// stack so; the frontend's driver does not (rule G2-2: it follows the elaboration).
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

    /// Entry 2 of step S4p: the head a binder's type shows, and `local_instance` decided at
    /// the consuming command.
    #[test]
    fn variable_heads_are_classified_later() {
        let ident = |s: &str| Syntax::mk_ident(Name::dotted(s));
        let binder = |id: &str, ty: Syntax| {
            node(
                "Lean.Parser.Term.explicitBinder",
                vec![
                    Syntax::mk_atom("("),
                    Syntax::mk_null_node(vec![ident(id)]),
                    Syntax::mk_null_node(vec![Syntax::mk_atom(":"), ty]),
                ],
            )
        };
        let app = |f: &str, a: &str| {
            node(
                "Lean.Parser.Term.app",
                vec![ident(f), Syntax::mk_null_node(vec![ident(a)])],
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
            binder("n", ident("Nat")),
            binder("c", app("AndThen", "Parser")),
            binder("x", app("n.T", "Nat")),
        ]));
        let top = v.innermost();
        assert_eq!(top.local_instance.as_deref(), Some("n"), "the text alone");
        assert_eq!(
            top.classes,
            vec![
                ("n".to_owned(), VarClass::Head(Name::dotted("Nat"))),
                ("c".to_owned(), VarClass::Head(Name::dotted("AndThen"))),
                // A dotted name headed by an earlier variable is a projection of it.
                ("x".to_owned(), VarClass::Unknown),
            ]
        );
        let nat_only = |h: &Name| *h == Name::dotted("Nat");
        assert_eq!(
            top.classified(&nat_only).local_instance.as_deref(),
            Some("c")
        );
        assert_eq!(top.classified(&|_| false), top, "no answer: the text's");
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

    /// Rule G2-2 (step S4w, part B): the stack moved by the scope operations of the
    /// elaboration. A new scope starts with the variables of the one it is in, a scope that
    /// ends takes its own with it, the outermost scope is never dropped, and only a `variable`
    /// command adds to the innermost scope.
    #[test]
    fn the_stack_follows_the_scope_operations() {
        let mut v = SectionVars::new();
        v.push_one();
        assert!(!v.in_scope());
        v.add_at_top(&node("Lean.Parser.Command.section", Vec::new()));
        assert!(!v.in_scope(), "only a `variable` command adds");
        v.add_at_top(&node("Lean.Parser.Command.variable", Vec::new()));
        assert!(v.in_scope());
        v.push_one();
        assert!(v.in_scope(), "a new scope inherits the variables");
        v.pop_one();
        assert!(v.in_scope(), "the scope around it keeps its own");
        v.pop_one();
        assert!(!v.in_scope(), "the scope of the variable ended");
        v.pop_one();
        v.pop_one();
        v.add_at_top(&node("Lean.Parser.Command.variable", Vec::new()));
        assert!(v.in_scope(), "the outermost scope is never dropped");
    }
}
