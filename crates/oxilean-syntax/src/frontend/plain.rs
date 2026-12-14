//! **The plain elaboration context** (wave W11, step S4n): when the port may decide what Lean's
//! ELABORATION of a command does by reading its text.
//!
//! Some decisions of the driver depend on what Lean's elaborator makes of a command, not on its
//! tree alone:
//! - **E1**, a definition the port enters as a parser constant or evaluates as a description
//!   (`command::pdef`);
//! - **E2**, a command whose effect comes from definitions a toolchain elaborator generates and
//!   elaborates (`syntax`, `syntax … :=`, `declare_syntax_cat`, `macro`, `notation`, the mixfix
//!   commands, `binder_predicate`, `elab`: every command the handlers register parsers,
//!   categories, aliases or rules for);
//! - **E3**, a template the port expands, with the antiquotation terms it evaluates (the right
//!   side of `macro`, `macro_rules`, `notation`, a `@[macro]` definition).
//!
//! Lean elaborates each of them in a context that holds more than the text: the scope's
//! section variables as locals AND as local instances, the instances and rules in force, the
//! options. A decision is **certain** only when [`plain_elaboration`] shows, from the text, that
//! the context is plain in every respect the elaborator reads; otherwise it is **undecided**,
//! the gap [`super::StateGapCause::ContextNotPlain`] carries the first condition that is not
//! shown ([`PlainCondition`]), and nothing enters the known set.
//!
//! - **E4**, a toolchain elaborator that elaborates commands it generates (`deriving`, the
//!   command and the clause of `inductive` / `structure`).
//!
//! The conditions this step implements (each with real-Lean fixtures under
//! `tests/fixtures/frontend/plain/`):
//! - **entry 3, foreign rules**: Lean expands the macros in force on everything it elaborates,
//!   also on what a toolchain elaborator generated (`pl_rule_term`, `pl_rule_decl`,
//!   `pl_deriv_cmd`, `pl_deriv_clause`); the driver passes the first rule from outside the
//!   toolchain that may be in force for a toolchain kind ([`PlainContext::foreign_rule`]).
//! - **entry 4, foreign instances**: instance synthesis finds an instance of the file or of an
//!   import before the toolchain's own (`pl_inst_andthen`, `pl_inst_coe`, `pl_inst_attr`,
//!   `pl_inst_ofnat`, `pl_inst_imp`); the driver passes the first instance from outside the
//!   toolchain whose conclusion it cannot show harmless ([`PlainContext::foreign_instance`]; the
//!   rule is the crate-private module `frontend::instances`; importers read
//!   [`crate::frontend::summary::ModuleSummary::foreign_instances`]).
//!   `attribute [-instance]` counts too (an erased toolchain instance, `pl_inst_erase`).
//! - **entry 5, what runs is not the text**: (a) a modifier or attribute of a definition off
//!   the allow-list ([`what_runs_not_text`]; `pl_noncomp`, `pl_implby`); (b) an option off the
//!   allow-list set in the scope ([`option_off_list`]; `pl_option`); (c) a name with several
//!   global readings is undecided inside the evaluator (`pl_ambig`).
//! - **channel I, local instances**: `withNewFVar` (`Lean/Meta/Basic.lean:2037-2041`) makes
//!   EVERY local whose type `isClass?` answers a local instance, whatever its binder; instance
//!   synthesis tries local instances first, and the used variable becomes a binder of the
//!   definition (`withUsed`, `Lean/Elab/MutualDef.lean:595-611`): the constant is no parser
//!   (real Lean on `pl_class`: `pExplCls (i : AndThen Parser) : Parser`). The definitions E2
//!   generates are elaborated under them too (`pl_syntax_inst`: under `variable [OfNat Nat
//!   1024]` every `syntax` fails with "unexpected parser type"). The port shows that a
//!   variable is no local instance where `isClassQuick?` (`Lean/Meta/Basic.lean:1610-1632`)
//!   answers `.none` from the written type alone: a universe (`.sort`), a type headed by an
//!   earlier variable (`.fvar`, also applied), a function type ending in one of these
//!   (`.forallE`: the body). A constant head is decided by the class table
//!   (`data/core.classes.jsonl`, the crate-private module `frontend::classes`; step S4p, entry
//!   2) at the CONSUMING command, in its scope, because Lean elaborates the scope's variables
//!   again at every command (`runTermElabM`, `Lean/Elab/Command.lean:1065-1092`): when every
//!   candidate of the head's resolution is a constant declared only by toolchain modules that
//!   the table shows no class whatever its arguments (no class, and no definition
//!   `isClassExpensive?` may unfold or reduce to a class, a variable or a head that may still
//!   reduce), the variable is no local instance (`pl_var_tc`, `sv_unused`: a `syntax` after
//!   `variable (n : Nat)` is known, as Lean registers it). The WIDE side stays for the rest: a
//!   user head (a type, `abbrev` or `def` of the file or of a module outside the toolchain:
//!   their class declarations are not read yet, `pl_var_user`), a head that resolves to
//!   nothing or to a dotted name with fields, every form without an identifier head, every
//!   head after an `attribute [class]` of the file (`addClass` makes any inductive type or
//!   axiom a class, a toolchain one too: `pl_var_attr`), and every head in a file that imports
//!   a module outside the toolchain (the summaries do not record `attribute [class]`).
//! - **channel N, names**: a section variable is a local and wins over a global for an atomic
//!   identifier and for the head of a dotted one. A definition (E1) or a right side the port
//!   evaluates (E3) that names a variable is undecided (`pl_macro`: with `variable (mkIdent :
//!   Name → Ident)` Lean's generated macro function takes a binder and the `[macro]` attribute
//!   fails; the port must not expand the template). The items of a `syntax` command are exempt:
//!   `resolveParserNameCore` (`Lean/Parser/Extension.lean:794-830`) resolves them with
//!   `resolveGlobalName`, among globals only; and the quotations a toolchain elaborator builds
//!   carry preresolved names and macro scopes (`quoteSyntax`, `Lean/Elab/Quotation.lean`), so
//!   no local captures them (except under `set_option hygiene false`, which the driver already
//!   treats as code it does not run).
//! - **the lists of the predicate, each member with its argument** (step S4o: a member is
//!   admitted only with the argument why it cannot change what Lean's elaboration yields at
//!   any value, position or form it can take; a condition the argument needs is in the code
//!   with real-Lean fixtures on each side; a member without an argument leaves its list):
//!   - the harmless-instance rule: only the CLASS head counts (the argument per position and
//!     form, priorities, default instances and the `SizeOf` instances Lean makes are in the
//!     module doc of `frontend::instances`; finding N1, `pl_inst_outparam`);
//!   - the option allow-list ([`option_off_list`]): `hygiene` (the driver reads it: at `false`
//!     a template defined without hygiene is not expanded, `pl_hyg`); `autoImplicit`,
//!     `relaxedAutoImplicit` (they bind an identifier that is unbound in a binder or a
//!     signature, `Lean/Elab/AutoBound.lean`; what E2 to E4 elaborate comes from toolchain
//!     quotations without unbound identifiers; for E1 real Lean on
//!     `handover/w11-s4o-work/probes/AutoImp.lean` with its control: at `false` the definition
//!     with an unbound `α` is declared with `sorry` and a later `syntax` naming its user still
//!     registers; the port's answer on that input, fixture `pl_autoimp`: every state known
//!     and every tree Lean's until step S4r, since then the gap at the user `qA := pA 5`,
//!     where a numeral at the parameter of the unbound type is not shown accepted,
//!     [`crate::command::pdef::accept`]);
//!     `quotPrecheck` (real Lean on `probes/Precheck.lean`: a failed precheck keeps the
//!     `notation`'s syntax and drops only its macro rule, a term elaboration rule that no
//!     parser state reads); the limits ONLY by value ([`LIMIT_OPTION_DEFAULTS`], finding N2);
//!     `linter.*`, `pp.*`, `trace.*`, `profiler`, `diagnostics`, `warningAsError` (messages
//!     only: `Lean/Log.lean:113`; no read of them for a decision in `Lean/Elab/Syntax.lean`,
//!     `Notation.lean`, `Macro.lean`, `MacroRules.lean`, `Mixfix.lean`, `DeclModifiers.lean`,
//!     `MutualDef.lean`, the narrow check of S4n, Q2(b)); `doc.*` (parse time: the engine
//!     reads `doc.verso` itself); `Elab.async` (the S4n argument and probes above);
//!   - the what-runs allow-list ([`what_runs_not_text`]): the doc comment, `private` /
//!     `public` and `protected` (names only: the tracker computes them), `meta` (the phase:
//!     step S2b's `meta` check), `unsafe` (the same code runs: `probes5/Partial.lean`
//!     registers); the parser attributes and `run_builtin_parser_attribute_hooks` /
//!     `run_parser_attribute_hooks` (the registrations the port applies), `combinator_formatter`
//!     / `combinator_parenthesizer` (a formatter, not a parser), `inherit_doc` / `builtin_doc`
//!     (documentation), `inline` (a compiler hint: the interpreter runs the same function);
//!     `implemented_by` and `extern` are decided by step S4h's text-evaluation hatch;
//!   - the rule that shows a section variable's type is no class: `isClassQuick?`
//!     (`Lean/Meta/Basic.lean:1610-1632`) answers `.none` for a sort, a type headed by a
//!     local (applied or not) and a function type ending in one, at every value of those
//!     forms; a constant head (also as the body of a function type) is decided by the class
//!     table at the consuming command, in its scope (`isClassQuickConst?` and
//!     `isClassExpensive?`, `:1602-1608`, `:1762-1794`: no class when every candidate of the
//!     resolution is a toolchain constant that is no class and no definition the table
//!     records as unfolding or reducing to a class, a variable or a stuck head; the argument
//!     in the module doc of `frontend::instances`); a user head, a file with `attribute
//!     [class]` and an importer of a module outside the toolchain stay undecided, as every
//!     other form does;
//!   - the exemption of `tactic` / `conv` kinds from the foreign-rule condition for E1 to E3:
//!     the quotations of `Lean/Elab/Syntax.lean`, `Notation.lean`, `Macro.lean`,
//!     `MacroRules.lean` and `Mixfix.lean` hold no tactic block, the port's evaluator refuses
//!     a parser body with `by` (`pl_by`), a template's tactic blocks are copied as syntax at
//!     E3 (elaborated where the expansion is used, under the conditions there), and an
//!     explicit `autoParam` is rule E's (step S4l); E4 counts every category.
//! - **hidden uses**: `by`, `‹t›` and the anonymous constructor may use a variable without
//!   naming it (`pl_by`: Lean keeps `pBy : Parser`; the port cannot see it: the wide side).
//! - **unreadable binders**: a `variable` binder the port cannot read by name or type.
//! - **the consumer rule** (entry 1, findings C3 and C4): before the port answers "unknown
//!   parser" about a name in a state it calls known, the name is resolved in the declaration
//!   set (the file's and the imported); a declared candidate that the constant table lacks and
//!   that is not certainly no parser is [`PlainCondition::UndecidedParserName`] (`pl_undec`,
//!   `pl_use`, `pl_inst_syntax`). "Certainly no parser" rests on: for the file's own names, the
//!   reading of the written type (`not_parsers`, step S4l); for the toolchain's names, the
//!   grammar data, which lists every parser constant of the toolchain; a module outside the
//!   toolchain gives no such answer (its declaration set does not say the type), so every name
//!   it declares is undecided. The rule is only as wide as the declaration set: constants the
//!   port does not record (`where` / `let rec` auxiliaries, generated names: group R3) are not
//!   covered.

use crate::command::pdef::vars::ScopeVars;
use crate::name::{Name, NameComponent};
use crate::syntax::Syntax;
use std::fmt;

/// The kind of an elaboration-dependent decision ([`plain_elaboration`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElabDecision {
    /// E1: a definition the port enters as a parser constant or evaluates as a description.
    Definition,
    /// E2: a command whose effect comes from definitions a toolchain elaborator generates and
    /// elaborates (the syntax-defining commands).
    Generating,
    /// E3: a template the port expands, with its antiquotation terms (a rule's right side).
    Template,
    /// E4: a toolchain elaborator that elaborates commands it generates, in a state the port
    /// calls known (the `deriving` command and every `deriving` clause, decided by the rule of
    /// the text since step S4s: the module documentation of `frontend::usercode`).
    Generated,
}

/// The first condition of a plain elaboration context that the port cannot show
/// ([`plain_elaboration`]); carried by the gap [`super::StateGapCause::ContextNotPlain`].
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum PlainCondition {
    /// A `variable` binder the port cannot read by name or by type: any decision may use it.
    VariablesUnreadable,
    /// Channel I: a section variable whose type the port cannot show is no class: Lean makes
    /// it a local instance (`withNewFVar`), whatever its binder. The variable's name, or
    /// `[anonymous instance]`.
    LocalInstance {
        /// The variable.
        variable: String,
    },
    /// Channel N: the text names a section variable (a local wins over a global).
    VariableNamed {
        /// The variable.
        variable: String,
    },
    /// A `by` block, `‹t›` or an anonymous constructor under section variables: a use the
    /// text does not show.
    HiddenUse,
    /// Entry 3: a macro or elaborator rule from outside the toolchain (of the file or of an
    /// import) may be in force for a toolchain kind that can occur in what the decision
    /// elaborates: Lean expands it there, also on what a toolchain elaborator generated.
    ForeignRule {
        /// The rule (its module or the file, and its kind).
        rule: String,
    },
    /// Entry 4: an instance from outside the toolchain (of the file or of an import) whose
    /// conclusion the port cannot show unable to match a goal of what the decision elaborates
    /// ([`crate::frontend::summary::ModuleSummary::foreign_instances`]): instance synthesis
    /// finds it before the toolchain's own.
    ForeignInstance {
        /// The instance (its module or the file, and how it is made).
        instance: String,
    },
    /// Entry 5 (a): a modifier or attribute of a definition the port evaluates (E1) that is not
    /// on the allow-list ([`what_runs_not_text`]): Lean may run other code than the text, or
    /// none (`implemented_by`, `noncomputable`: real Lean refuses the later `syntax`).
    WhatRuns {
        /// The modifier or attribute.
        modifier: String,
    },
    /// Entry 5 (b): an option set in the scope that is off the allow-list ([`option_off_list`]):
    /// it may change what Lean elaborates or generates.
    OptionSet {
        /// The option.
        option: String,
    },
    /// The consumer rule: a parser name that resolves to a declared constant the constant table
    /// lacks and that is not certainly no parser.
    UndecidedParserName {
        /// The declared constant.
        name: Name,
    },
    /// Step S4t (group R3, [`crate::env::generated`]): a conclusion from absence on a name or a
    /// namespace that Lean may have generated (the port's declaration set is a lower bound):
    /// the decision that took it is not known to be Lean's.
    GeneratedNameInDoubt {
        /// The name (or namespace) in doubt.
        name: Name,
        /// `true` for a namespace.
        namespace: bool,
        /// The generator that may have made it.
        generator: String,
    },
}

impl PlainCondition {
    /// A short stable label of the condition (the tables of the full runs group by it).
    pub fn label(&self) -> &'static str {
        match self {
            PlainCondition::VariablesUnreadable => "variables-unreadable",
            PlainCondition::LocalInstance { .. } => "local-instance",
            PlainCondition::VariableNamed { .. } => "variable-named",
            PlainCondition::HiddenUse => "hidden-use",
            PlainCondition::ForeignRule { .. } => "foreign-rule",
            PlainCondition::ForeignInstance { .. } => "foreign-instance",
            PlainCondition::WhatRuns { .. } => "what-runs",
            PlainCondition::OptionSet { .. } => "option-set",
            PlainCondition::UndecidedParserName { .. } => "undecided-parser-name",
            PlainCondition::GeneratedNameInDoubt { .. } => "generated-name-in-doubt",
        }
    }
}

impl fmt::Display for PlainCondition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PlainCondition::VariablesUnreadable => {
                write!(f, "a `variable` binder the port cannot read by name or type")
            }
            PlainCondition::LocalInstance { variable } => write!(
                f,
                "the section variable `{variable}` may be a local instance (its type is not shown to be no class)"
            ),
            PlainCondition::VariableNamed { variable } => {
                write!(f, "the text names the section variable `{variable}`")
            }
            PlainCondition::HiddenUse => write!(
                f,
                "a `by` block, `‹t›` or an anonymous constructor under section variables"
            ),
            PlainCondition::ForeignRule { rule } => write!(
                f,
                "{rule} may be in force for a toolchain kind of what the decision elaborates"
            ),
            PlainCondition::ForeignInstance { instance } => write!(
                f,
                "{instance} may be found by instance synthesis for a goal of what the decision elaborates"
            ),
            PlainCondition::WhatRuns { modifier } => write!(
                f,
                "the modifier or attribute `{modifier}` of the definition is not on the allow-list of what cannot change the code Lean runs"
            ),
            PlainCondition::OptionSet { option } => write!(
                f,
                "the option `{option}` is set in the scope and is not on the allow-list of options that cannot change what the decision elaborates"
            ),
            PlainCondition::UndecidedParserName { name } => write!(
                f,
                "the parser name resolves to the declared constant `{name}`, which the constant table lacks and which is not certainly no parser"
            ),
            PlainCondition::GeneratedNameInDoubt {
                name,
                namespace,
                generator,
            } => write!(
                f,
                "the {} `{name}` is absent from the port's declarations, but Lean may have generated it ({generator})",
                if *namespace { "namespace" } else { "name" }
            ),
        }
    }
}

/// Which branches of [`plain_elaboration`] a planted fault switches off (feature
/// `instrument-faults`; all `true` otherwise).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlainChecks {
    /// Channel I.
    pub local_instances: bool,
    /// Channel N.
    pub names: bool,
    /// Hidden uses.
    pub hidden_uses: bool,
    /// Entry 3, foreign rules.
    pub foreign_rules: bool,
    /// Entry 4, foreign instances.
    pub foreign_instances: bool,
    /// Entry 5 (a), what runs.
    pub what_runs: bool,
    /// Entry 5 (b), options.
    pub options: bool,
}

impl Default for PlainChecks {
    fn default() -> PlainChecks {
        PlainChecks {
            local_instances: true,
            names: true,
            hidden_uses: true,
            foreign_rules: true,
            foreign_instances: true,
            what_runs: true,
            options: true,
        }
    }
}

/// What the caller knows of the context besides the command's text ([`plain_elaboration`]).
#[derive(Clone, Debug, Default)]
pub struct PlainContext {
    /// The section variables in scope at the command ([`ScopeVars`]).
    pub vars: ScopeVars,
    /// Entry 3: the first rule from outside the toolchain that may be in force for a toolchain
    /// kind that can occur in what the decision elaborates (for E1 to E3 the categories other
    /// than `tactic` and `conv`, for E4 every category), as the driver computes it from the
    /// file's rules and the imports' summaries; `None`: none.
    pub foreign_rule: Option<String>,
    /// Entry 4: the first instance from outside the toolchain in force whose conclusion is not
    /// shown harmless ([`crate::frontend::summary::ModuleSummary::foreign_instances`]); `None`:
    /// none.
    pub foreign_instance: Option<String>,
    /// Entry 5 (a), for [`ElabDecision::Definition`]: the first modifier or attribute of the
    /// definition that is not on the allow-list ([`what_runs_not_text`]); `None`: none.
    pub what_runs: Option<String>,
    /// Entry 5 (b): the first option set in the command's scope that is off the allow-list
    /// ([`option_off_list`]); `None`: none.
    pub option: Option<String>,
}

/// **The predicate**: `Ok(())` when the port can show that the elaboration context of
/// `decision` on the command `cmd` is plain, else the first condition not shown, in the order:
/// a foreign rule in force (entry 3), a foreign instance in force (entry 4), for E1 a modifier
/// or attribute off the allow-list (entry 5 (a)), an option off the allow-list (entry 5 (b)),
/// unreadable binders, a named variable (channel N), a
/// variable that may be a local instance (channel I), a hidden use. For
/// [`ElabDecision::Generating`] and [`ElabDecision::Generated`] the text's names do not count:
/// what the toolchain elaborator generates carries preresolved names; for E4 the section
/// variables, the foreign instances and the options do not count either: the toolchain's
/// deriving handlers generate declarations only, so only a foreign rule can change the parser
/// state after them (instance 4).
///
/// ```
/// use oxilean_syntax::frontend::plain::{
///     plain_elaboration, ElabDecision, PlainChecks, PlainCondition, PlainContext,
/// };
/// use oxilean_syntax::syntax::Syntax;
/// let cmd = Syntax::mk_null_node(Vec::new());
/// // No section variables and no foreign rule: plain.
/// let plain = PlainContext::default();
/// assert_eq!(
///     plain_elaboration(ElabDecision::Generating, &cmd, &plain, PlainChecks::default()),
///     Ok(())
/// );
/// // A rule from outside the toolchain on a toolchain kind: undecided.
/// let ruled = PlainContext { foreign_rule: Some("a rule".to_owned()), ..PlainContext::default() };
/// assert!(matches!(
///     plain_elaboration(ElabDecision::Definition, &cmd, &ruled, PlainChecks::default()),
///     Err(PlainCondition::ForeignRule { .. })
/// ));
/// ```
pub fn plain_elaboration(
    decision: ElabDecision,
    cmd: &Syntax,
    context: &PlainContext,
    checks: PlainChecks,
) -> Result<(), PlainCondition> {
    if checks.foreign_rules {
        if let Some(rule) = &context.foreign_rule {
            return Err(PlainCondition::ForeignRule { rule: rule.clone() });
        }
    }
    // E4: the toolchain's deriving handlers generate declarations only (instance 4 of step
    // S4n, from Lean's source: `Lean/Elab/Deriving/{BEq,DecEq,FromToJson,Hashable,Inhabited,
    // LawfulBEq,Nonempty,Ord,ReflBEq,Repr,SizeOf,ToExpr,TypeName}.lean`,
    // `Lean/Server/Rpc/Deriving.lean`, the delta deriving of `Lean/Elab/Deriving/Basic.lean`
    // :225-268 elaborate `def`, `partial def`, `instance`, `opaque`, `unsafe def`, `inductive`,
    // `mutual` blocks of them, `attribute [method_specs] i` and `variable … in instance`):
    // whatever they elaborate to, they register no syntax and change no scope, so the
    // conditions that change only what a definition elaborates to (instances, options,
    // section variables) do not reach the parser state; a foreign rule does (it changes which
    // commands are elaborated).
    if decision == ElabDecision::Generated {
        return Ok(());
    }
    if checks.foreign_instances {
        if let Some(instance) = &context.foreign_instance {
            return Err(PlainCondition::ForeignInstance {
                instance: instance.clone(),
            });
        }
    }
    if checks.what_runs && decision == ElabDecision::Definition {
        if let Some(modifier) = &context.what_runs {
            return Err(PlainCondition::WhatRuns {
                modifier: modifier.clone(),
            });
        }
    }
    if checks.options {
        if let Some(option) = &context.option {
            return Err(PlainCondition::OptionSet {
                option: option.clone(),
            });
        }
    }
    let vars = &context.vars;
    if !vars.any {
        return Ok(());
    }
    if vars.unreadable {
        return Err(PlainCondition::VariablesUnreadable);
    }
    let (named, hidden) = if decision == ElabDecision::Generating {
        (None, false)
    } else {
        names_and_hidden_uses(cmd, &vars.names)
    };
    if checks.names {
        if let Some(variable) = named {
            return Err(PlainCondition::VariableNamed { variable });
        }
    }
    if checks.local_instances {
        if let Some(variable) = &vars.local_instance {
            return Err(PlainCondition::LocalInstance {
                variable: variable.clone(),
            });
        }
    }
    if checks.hidden_uses && hidden && decision == ElabDecision::Definition {
        return Err(PlainCondition::HiddenUse);
    }
    Ok(())
}

/// The first section variable the text names (an identifier whose first component is a
/// variable's name: an atomic identifier or the head of a dotted one), and whether it holds a
/// `by` block, `‹t›` or an anonymous constructor.
fn names_and_hidden_uses(cmd: &Syntax, names: &[Name]) -> (Option<String>, bool) {
    let heads: Vec<String> = names.iter().map(|n| n.to_string()).collect();
    let mut named: Option<String> = None;
    let mut hidden = false;
    let mut stack = vec![cmd];
    while let Some(t) = stack.pop() {
        if t.is_ident() {
            let id = t.get_id().erase_macro_scopes();
            if let Some(NameComponent::Str(first)) = id.components().first() {
                if named.is_none() && heads.iter().any(|h| h.as_str() == &**first) {
                    named = Some(first.to_string());
                }
            }
            continue;
        }
        if t.is_atom() && matches!(t.get_atom_val(), "by" | "‹" | "⟨") {
            hidden = true;
        }
        stack.extend(t.get_args().iter());
    }
    (named, hidden)
}

/// **Entry 5 (a)**: the first modifier or attribute of the declaration `decl` (a
/// `Lean.Parser.Command.declaration`; `declModifiers`, `Lean/Parser/Command.lean:114-121`) that
/// is not on the allow-list of what cannot change the code Lean runs for the constant; `None`
/// when every one is on it. `is_parser_attr` answers whether a simple attribute name is a
/// parser attribute of a category in force.
///
/// The allow-list, each member from Lean's source:
/// - the doc comment, `private` / `public`, `protected` (`Lean/Elab/DeclModifiers.lean`: the
///   name's visibility and how it resolves, not the code), `meta` (the module system's phase
///   mark, followed by the driver's meta marks), `unsafe` (`Lean/Elab/PreDefinition`: the
///   constant is compiled from its value as written; real Lean on
///   `handover/w11-s4n-work/probes5/Partial.lean`: the parser registers and runs);
/// - the parser attributes `<cat>_parser` (`ParserAttribute.add`, `Lean/Parser/Extension.lean`:
///   they register the constant's parser, which is what the port models), the hooks
///   `run_builtin_parser_attribute_hooks` / `run_parser_attribute_hooks` (they run the
///   formatter and parenthesizer hooks, `Lean/Parser/Extension.lean`), `combinator_formatter` /
///   `combinator_parenthesizer` (`Lean/PrettyPrinter/Formatter.lean`, `Parenthesizer.lean`:
///   pretty-printer tables), `inherit_doc` / `builtin_doc` (documentation only), `inline`
///   (`Lean/Compiler/InlineAttrs.lean`: a hint to the compiler, the value is the same).
///
/// Not decided here: `implemented_by` and `extern` (real Lean on `probes5/ImplBy.lean`: the
/// later `syntax` fails "(interpreter) unknown declaration") are step S4h's hatches of text
/// evaluation (`frontend::text_eval`): the constant is entered and every consumer, in the file
/// and in importers, is the gap `TextEvaluationDiffers` (`pl_implby`).
///
/// Off the list, among others: `noncomputable` (real Lean on `probes5/Noncomp.lean`: no code,
/// the later `syntax` fails "(interpreter) unknown declaration"), `partial`, `nonrec`,
/// `macro_inline` and every attribute of another syntax kind: undecided (the wide side).
///
/// ```
/// use oxilean_syntax::frontend::plain::what_runs_not_text;
/// use oxilean_syntax::syntax::Syntax;
/// // A node without modifiers: nothing off the list.
/// assert_eq!(what_runs_not_text(&Syntax::mk_null_node(Vec::new()), &|_| false), None);
/// ```
pub fn what_runs_not_text(decl: &Syntax, is_parser_attr: &dyn Fn(&Name) -> bool) -> Option<String> {
    let mods = decl.get_arg(0);
    // Arguments 2 to 6 of `declModifiers`: visibility, protected, meta / noncomputable,
    // unsafe, partial / nonrec.
    for i in 4..7 {
        let m = mods.get_arg(i);
        if let Some(first) = m.get_args().first() {
            let kw = first
                .get_kind()
                .last_str()
                .map(|s| s.to_owned())
                .unwrap_or_default();
            let kw = kw.trim_matches(|c| c == '«' || c == '»').to_owned();
            if !matches!(kw.as_str(), "meta" | "unsafe") {
                return Some(kw);
            }
        }
    }
    let attrs = mods.get_arg(1);
    let instances = attrs
        .get_args()
        .first()
        .map(|a| a.get_arg(1).get_args().to_vec())
        .unwrap_or_default();
    for inst in instances.iter().filter(|x| !x.is_atom()) {
        let attr = inst.get_arg(1);
        // `@[extern …]`: step S4h's hatch of text evaluation decides it (below).
        if attr.is_of_kind(&Name::dotted("Lean.Parser.Attr.extern")) {
            continue;
        }
        if !attr.is_of_kind(&Name::dotted("Lean.Parser.Attr.simple")) {
            return Some(attr.get_kind().to_string());
        }
        let name = attr.get_arg(0).get_id().erase_macro_scopes();
        let text = name.to_string();
        let allowed = is_parser_attr(&name)
            || matches!(
                text.as_str(),
                "run_builtin_parser_attribute_hooks"
                    | "run_parser_attribute_hooks"
                    | "combinator_formatter"
                    | "combinator_parenthesizer"
                    | "inherit_doc"
                    | "builtin_doc"
                    | "inline"
                    | "implemented_by"
            );
        if !allowed {
            return Some(text);
        }
    }
    None
}

/// **Entry 5 (b)**: the first option set in `options` (the scope's, `set_option` and
/// `set_option … in`) that is off the allow-list of options that cannot change what a
/// parser definition, a syntax-defining command, a template or a `deriving` handler elaborates
/// to or generates; `None` when every one is on it.
///
/// The allow-list (the brief of step S4n names `hygiene`, `autoImplicit`, `quotPrecheck` and
/// the limits; each member from Lean's source): `hygiene` (read by the driver itself:
/// `frontend::hygiene`; real Lean on `handover/w11-s4n-work/probes5/Hyg.lean`: the
/// expanded `syntax` registers), `autoImplicit` / `relaxedAutoImplicit` (unbound names of a
/// binder: `Lean/Elab/AutoBound.lean`), `quotPrecheck` (`Lean/Elab/Quotation/Precheck.lean`:
/// a check that errors or not, not what is generated), the limits of
/// [`LIMIT_OPTION_DEFAULTS`] (`maxHeartbeats`, `maxRecDepth`, `synthInstance.maxHeartbeats`,
/// `synthInstance.maxSize`, `maxUniverseOffset`) ONLY at a natural-number value not below
/// Lean's default, or `0` for the two heartbeat limits (no limit: `Lean/CoreM.lean:30-33`,
/// `Lean/Meta/SynthInstance.lean:20-23`): a raised limit only lets more elaboration succeed
/// (step S4o, finding N2 of the narrow check of S4n; lowered, real Lean fails parser
/// definitions, `syntax` and `declare_syntax_cat`: `pl_lim_def`, `pl_lim_hb`,
/// `pl_lim_syntax`, `pl_lim_cat`, `pl_lim_global`; `maxUniverseOffset` lowered is a gap
/// although Lean registers in `pl_lim_univ`: the wide side; `pl_lim_zero` and `pl_option`
/// raised: known), every option under `linter.`, `pp.`, `trace.`, `doc.` (linters, the pretty printer,
/// traces, the documentation parser the engine already reads), `profiler`, `diagnostics`,
/// `warningAsError` (messages), `Elab.async` (`Lean/CoreM.lean:977` `compileDecls`,
/// `Lean/AddDecl.lean:186`, `Lean/Elab/MutualDef.lean:1240` (theorem bodies),
/// `Lean/Elab/Command.lean:556-623`: kernel checks, compilation and proofs move to tasks, what
/// is elaborated and when a registration takes effect stay; the command line sets it `true`
/// by default, `Lean/Elab/Frontend.lean:292`; real Lean on
/// `handover/w11-s4n-work/probes7/Async_{true,false,none}.lean` and `pl_async`: the same
/// registrations at the same commands). Anything else: undecided (the wide side).
///
/// **`maxSynthPendingDepth` (step S4s, entry D1)** is a limit of [`LIMIT_OPTION_DEFAULTS`]
/// (Lean's default 1, `Lean/Meta/Basic.lean:656-659`; Mathlib's lakefile sets 3), allowed at a
/// value not below 1. Lean reads it for a decision only in `synthPendingImp`
/// (`Lean/Meta/SynthInstance.lean:1442-1443`), and once more for the text of a diagnostics
/// message (`Lean/Meta/Diagnostics.lean:108`, which decides nothing): a pending instance problem met by `isDefEq` or
/// `whnf` (`Lean/Meta/ExprDefEq.lean:306,658,2183`, `Lean/Meta/WHNF.lean:784`) at a nesting
/// depth above the limit is refused (`recordSynthPendingFailure`) instead of solved, and a
/// refused problem makes `isDefEq` answer `false`, so that the elaborator goes on another way:
/// a raised value can change an elaboration, in principle even make one fail that succeeds at
/// 1 (step S4t, finding B2 of the check of S4s). (The synthesis cache key holds the current
/// depth, `:1292`, not the limit; entries record the option they read.) The row rests on two
/// facts, not on a claim that a value cannot make elaboration fail: no decision the port calls
/// known raises a pending problem nested deeper than 1 (the argument below), and none calls
/// `synthPending` at all (measured: the 71 fixtures and the reviewer's
/// `handover/w11-s4s-check/b/probes/ShapesM.lean` at 0, 1 and 3, 0 traced calls before its
/// marker). So an elaboration in which no pending problem is nested deeper than 1 runs the
/// same steps at every value at or above 1, and a raised value changes an elaboration only
/// where the default refuses a problem at depth 2. Such a refusal needs an instance whose conclusion holds a projection of
/// one of its own instance arguments, nested three times (real Lean on
/// `handover/w11-s4s-work/msd/probe/msd_chain3.lean`: `T 0` fails at 1, is found at 3); the
/// decisions the port calls known elaborate no such problem: a parser definition's value is
/// shown accepted only with each argument at its own type (`command::pdef::accept`), whose
/// instance problems are the toolchain's at toolchain types (`HAndThen Parser Parser`,
/// `OfNat Nat`), solved by `synthesizeSyntheticMVars` at depth 0; what `syntax`, `notation`
/// and `macro` register is their parser description, not the elaboration of a right side;
/// an antiquotation term the port evaluates is one of its closed set; a user function whose
/// instance argument needs a user instance is no value the port shows accepted, and a term
/// with a user class at its head is no template the port expands (`pl_msd_pdef1`,
/// `pl_msd_pdef3`: Lean registers `pT` at 3 and not at 1, the port names the gap at the parser
/// function with the instance binder at both values; `pl_msd_macro1`, `pl_msd_macro3`: Lean
/// registers `zzm7` at 3 and not at 1, the port names the gap at the `macro`, rule E, or under
/// the opt-in at its use, `MacroNotExpanded`); the instances of a `deriving` count whether or
/// not Lean makes them. Measured: each of the 71 plain fixtures of step S4r through real Lean
/// (`goldparse`) at 0, 1 and 3 gives the same trees, token and kind sets, declarations and
/// errors, and with `trace.Meta.synthPending` no fixture calls `synthPending` at all, at 0 or
/// at 1 (`handover/w11-s4s-work/msd/`). `0` refuses at depth 1 (`msd_chain3.lean`: `R 0` needs one
/// level, found at 0; `msd_ctl.lean`: `P 0`, nested once more, refused at 0, found at 1; its
/// trace, switched on after the header as in the measured copies of the fixtures, shows the
/// refusals). `0` stays a gap, as a wide side by choice (`pl_msd_zero`): real Lean shows no
/// difference at 0 on the shapes the port accepts (`ShapesM.lean`, the 71 fixtures;
/// `pl_msd_zero` registers at 0 as at 1), and `msd_ctl.lean` is not the reason (it is a
/// user-class chain the port gaps anyway); allowing 0 would need the argument, from the code
/// and not only measured, that no decision the port calls known calls `synthPending` (finding
/// B1 of the check of S4s), which this crate does not make.
///
/// ```
/// use oxilean_syntax::frontend::plain::option_off_list;
/// use oxilean_syntax::parser::Options;
/// assert_eq!(option_off_list(&Options::new()), None);
/// ```
pub fn option_off_list(options: &crate::parser::Options) -> Option<String> {
    options.iter().find_map(|(name, value)| {
        let text = name.to_string();
        if let Some(limit) = LIMIT_OPTION_DEFAULTS.iter().find(|l| l.name == text) {
            return (!limit.allows(value)).then(|| format!("{text} (below its default)"));
        }
        let first = name
            .components()
            .first()
            .and_then(|c| match c {
                NameComponent::Str(s) => Some(s.to_string()),
                NameComponent::Num(_) => None,
            })
            .unwrap_or_default();
        let allowed = matches!(
            text.as_str(),
            "hygiene"
                | "autoImplicit"
                | "relaxedAutoImplicit"
                | "quotPrecheck"
                | "profiler"
                | "diagnostics"
                | "warningAsError"
                | "Elab.async"
        ) || (name.components().len() > 1
            && matches!(first.as_str(), "linter" | "pp" | "trace" | "doc"));
        (!allowed).then_some(text)
    })
}

/// A limit option of Lean with its default value, as Lean declares it
/// (`register_builtin_option … : Nat := { defValue := … }`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LimitOption {
    /// The option's name.
    pub name: &'static str,
    /// Lean's default value.
    pub default: u64,
    /// Whether `0` means no limit.
    pub zero_is_unlimited: bool,
    /// Where Lean declares it (pinned toolchain, file and line).
    pub source: &'static str,
}

impl LimitOption {
    /// Whether the value is allowed: a natural number not below the default, or `0` when that
    /// means no limit. For a limit on search work (`maxRecDepth`, the heartbeats, the sizes) an
    /// allowed value cannot make elaboration fail where the default does not; for
    /// `maxSynthPendingDepth` that is not so (a refused pending problem makes `isDefEq` answer
    /// `false` and the elaborator take another way): that row rests on the argument of
    /// [`option_off_list`] that no decision the port calls known calls `synthPending`.
    pub fn allows(&self, value: &crate::parser::DataValue) -> bool {
        match value {
            crate::parser::DataValue::OfNat(n) => {
                (self.zero_is_unlimited && n.is_zero())
                    || *n >= crate::syntax::lit::Nat::from(self.default)
            }
            _ => false,
        }
    }
}

/// The limit options on the allow-list of [`option_off_list`], with Lean's defaults (step S4o).
/// The test `tests/frontend_plain_lean.rs` `limit_defaults_are_leans` compares every value with
/// real Lean's `getOptionDecls` (through `OXILEAN_LEAN_BIN`).
///
/// ```
/// use oxilean_syntax::frontend::plain::{option_off_list, LIMIT_OPTION_DEFAULTS};
/// use oxilean_syntax::parser::{DataValue, Options};
/// use oxilean_syntax::name::Name;
/// let rec_depth = LIMIT_OPTION_DEFAULTS.iter().find(|l| l.name == "maxRecDepth");
/// assert_eq!(rec_depth.map(|l| l.default), Some(512));
/// let low = Options::new().set(Name::mk_simple("maxRecDepth"), DataValue::OfNat(4u64.into()));
/// assert!(option_off_list(&low).is_some());
/// let high = Options::new().set(Name::mk_simple("maxRecDepth"), DataValue::OfNat(2000u64.into()));
/// assert_eq!(option_off_list(&high), None);
/// ```
pub const LIMIT_OPTION_DEFAULTS: &[LimitOption] = &[
    LimitOption {
        name: "maxRecDepth",
        default: 512,
        zero_is_unlimited: false,
        source: "Lean/Util/RecDepth.lean:15-16 (defaultMaxRecDepth, Init/Prelude.lean:5007)",
    },
    LimitOption {
        name: "maxHeartbeats",
        default: 200000,
        zero_is_unlimited: true,
        source: "Lean/CoreM.lean:30-31",
    },
    LimitOption {
        name: "synthInstance.maxHeartbeats",
        default: 20000,
        zero_is_unlimited: true,
        source: "Lean/Meta/SynthInstance.lean:20-21",
    },
    LimitOption {
        name: "synthInstance.maxSize",
        default: 128,
        zero_is_unlimited: false,
        source: "Lean/Meta/SynthInstance.lean:30-31",
    },
    LimitOption {
        name: "maxUniverseOffset",
        default: 32,
        zero_is_unlimited: false,
        source: "Lean/Elab/Level.lean:48-49",
    },
    // Step S4s, entry D1: read only at `Lean/Meta/SynthInstance.lean:1442-1443` (the argument
    // in the documentation of [`option_off_list`]; real Lean: the `pl_msd_*` fixtures).
    LimitOption {
        name: "maxSynthPendingDepth",
        default: 1,
        zero_is_unlimited: false,
        source: "Lean/Meta/Basic.lean:656-659",
    },
];
