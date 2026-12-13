//! **Instances from outside the toolchain** (wave W11, step S4n, entry 4): the instances a
//! command makes whose conclusion the port cannot show to be unable to match a goal of the
//! terms Lean elaborates for the decisions E1 to E4 ([`super::plain`]).
//!
//! Lean's instance synthesis (`Lean/Meta/SynthInstance.lean`, `getInstances`: the discrimination
//! tree of `instanceExtension`, newest first at equal priority) finds a global instance of the
//! file or of an import before the toolchain's own. Real Lean (probes
//! `handover/w11-s4n-work/probes/Inst4.lean`, `Coe4.lean`, `OfNat4.lean`, each with a control;
//! fixtures `pl_inst_andthen`, `pl_inst_coe`, `pl_inst_ofnat`, `pl_inst_attr`, `pl_inst_imp`):
//! an instance of `AndThen Parser`, of `Coe String Parser` (also made by `attribute
//! [instance]`) or of `OfNat Nat 1024` changes what a later parser definition elaborates to, or
//! the precedence in the description a later `syntax` generates; the port, which reads the
//! text, neither sees nor runs it.
//!
//! **The rule (step S4o, finding N1 of the narrow check of S4n)**: an instance from outside
//! the toolchain is harmless ONLY when the CLASS of its conclusion (the head after the
//! premises: `→`, `∀`, dependent arrows are skipped, their binders become locals) is a
//! constant the port knows as a `structure`, `inductive`, `class`, `class inductive` or
//! `class abbrev` declared outside the toolchain (the file's own and the import closure's,
//! [`super::summary::ModuleSummary::user_types`]). Every instance of a TOOLCHAIN class is
//! foreign, whatever its arguments. The argument, per position and form:
//! - A goal the decisions E1 to E4 elaborate has a toolchain class (the toolchain's terms, and
//!   the user's parser terms, which the port evaluates only through toolchain combinators) or
//!   is a subgoal of a toolchain instance's premises (toolchain classes again). An instance is
//!   tried for a goal only when the discrimination-tree keys of its conclusion match the goal
//!   (`Lean/Meta/Instances.lean:388`, `getInstances` in `Lean/Meta/SynthInstance.lean`); a
//!   rigid user head as CLASS never matches a toolchain class. A user head is rigid: an
//!   `abbrev` or reducible definition is never in `user_types` (it unfolds in the keys).
//! - A user head as an ARGUMENT protects nothing: at an out-parameter the goal holds a fresh
//!   metavariable during the lookup (`HAndThen`'s third parameter, `Init/Prelude.lean:1599`;
//!   real Lean on `handover/w11-s4n-check/probes/OutParam.lean`, fixture `pl_inst_outparam`:
//!   `instance : HAndThen Parser Parser T` is picked for `>>` in a later parser definition),
//!   and once one instance yields a user type, an instance from that type (`Coe T Parser`)
//!   becomes reachable. Telling out-parameters from other positions needs the classes'
//!   parameter data from Lean's environment (the next step); until then the wide side.
//! - Priorities (`instance (priority := p)`) change the ORDER in which matching instances are
//!   tried (`Lean/Meta/SynthInstance.lean:237`, `insertionSort` by priority), never which
//!   instances match: the rule is the same at every priority.
//! - `@[default_instance]` / `attribute [default_instance]` (`Lean/Parser/Attr.lean:48`,
//!   `Lean/Meta/Instances.lean:500-518`): Lean applies a default instance to a problem stuck
//!   on a metavariable (`Lean/Elab/SyntheticMVars.lean:136-202`, `synthesizeUsingDefault`),
//!   also on a toolchain instance; always foreign, whatever the class (the wide side).
//! - The instances Lean makes unasked: the `SizeOf` instance of every inductive type, structure
//!   and class (`Lean/Meta/SizeOf.lean:528`, `registerInstance` of `T._sizeOf_inst : ∀ params
//!   [SizeOf params], SizeOf (T params)`, called from `Lean/Elab/MutualInductive.lean:1580`)
//!   is NOT counted: `SizeOf (α : Sort u)` has no out-parameter or semi-out-parameter
//!   (`Init/SizeOf.lean:30`), and synthesis runs under `withNewMCtxDepth`
//!   (`Lean/Meta/SynthInstance.lean:1297`), so a metavariable of the goal is never assigned to
//!   `T`: the instance matches only a goal that names `T` already, which no toolchain term
//!   forms and which a user term forms with the same answer at every input (Lean generates the
//!   instance from the type alone). The parent projections of a class
//!   (`Lean/Elab/Structure.lean:1509-1517`, `addParentInstances`, only for a `class` keyword
//!   and a parent that is a class) and the delta deriving (`Lean/Elab/Deriving/Basic.lean:267`)
//!   are read below. These three are every `registerInstance` / `addInstance` call on the
//!   command path at the pinned version (`Lean/Meta/Instances.lean:414,433` define them); the
//!   other callers are `Lean/Elab/Tactic/Classical.lean:24-29` (a local instance inside one
//!   tactic block, its scope popped after it) and `Sym.registerInstance` of `grind` (a cache
//!   of one tactic run, `Lean/Meta/Sym/Arith/Classify.lean:38`), neither visible to a later
//!   command.
//!
//! Every way of making an instance counts, each with its own label (the run tables count rows
//! by form): an `instance` declaration (any `attrKind`: `scoped` and `local` ones count from
//! their command on, the wide side), the `instance` attribute on a declaration or in an
//! `attribute` command (the latter always: the port does not read the constant's type there;
//! the wide side for `class abbrev`'s `attribute [instance] C.mk`, whose class is the user's),
//! the parents of a `class` (`toParent` projections are instances), the parents of a
//! `class abbrev` (`Init/NotationExtra.lean:302`: it expands to `class C extends D₁, …, Dₙ`
//! and `attribute [instance] C.mk`), `deriving instance C for T` (harmless when `C` has a user
//! head), the `deriving` clause of `structure`, `inductive`, `class` and `def`
//! (`optDeriving` / `optDefDeriving`, `Lean/Parser/Command.lean:220-243`: an instance of each
//! class for the declared type; harmless when the class has a user head),
//! `attribute [-instance]` (an erased instance the toolchain's terms may need; always) and the
//! `default_instance` attribute (always). `@[class] structure S extends D` makes no parent
//! instance (`view.isClass` is the `class` keyword only, `Lean/Elab/Structure.lean:416,1415`).
//! A head that names a binder of the instance or a section variable is a local, not the global.

use crate::name::Name;
use crate::syntax::Syntax;

fn k(s: &str) -> Name {
    Name::dotted(s)
}

/// What the reader needs from the command's scope.
pub(crate) struct InstanceScope<'a> {
    /// Whether an identifier resolves (in the command's scope) to at least one constant and
    /// every candidate is a type declared outside the toolchain.
    pub(crate) user_type: &'a dyn Fn(&Name) -> bool,
    /// The names of the section variables in scope (locals: they win over globals).
    pub(crate) var_names: &'a [Name],
    /// The planted fault `InstanceErasureIgnored` (feature `instrument-faults`).
    #[cfg(feature = "instrument-faults")]
    pub(crate) erasures_ignored: bool,
    /// The planted fault `ArgumentHeadsHarmless` (feature `instrument-faults`): S4n's argument
    /// rule.
    #[cfg(feature = "instrument-faults")]
    pub(crate) argument_heads: bool,
}

impl InstanceScope<'_> {
    /// Whether S4n's argument rule is planted (never without the feature).
    fn argument_heads(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            self.argument_heads
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            false
        }
    }
}

/// The instances the command `stx` makes whose conclusion is not shown harmless, described
/// for the gap (`instance `name` of `C``, …). Empty: none.
pub(crate) fn instances_not_shown_harmless(stx: &Syntax, scope: &InstanceScope<'_>) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![stx];
    while let Some(t) = stack.pop() {
        let kind = t.get_kind();
        if kind == k("Lean.Parser.Command.declaration") {
            declaration(t, scope, &mut out);
            continue;
        }
        if kind == k("Lean.Parser.Command.attribute") {
            let adds =
                t.get_arg(2).get_args().iter().any(|a| {
                    a.is_of_kind(&k("Lean.Parser.Term.attrInstance")) && is_instance_attr(a)
                });
            if adds {
                out.push(format!(
                    "`attribute [instance]` on {}",
                    idents(t.get_arg(4)).join(", ")
                ));
            }
            let defaults = t.get_arg(2).get_args().iter().any(|a| {
                a.is_of_kind(&k("Lean.Parser.Term.attrInstance")) && is_default_instance_attr(a)
            });
            if defaults {
                out.push(format!(
                    "`attribute [default_instance]` on {}",
                    idents(t.get_arg(4)).join(", ")
                ));
            }
            // `attribute [-instance] c` (`eraseAttr`, `"-" rawIdent`): an instance the
            // toolchain's terms may need is no longer found (real Lean on
            // `handover/w11-s4n-work/probes6/Erase.lean`: after erasing
            // `Lean.Parser.instAndThenParser`, `ident >> ident` fails to synthesize; fixture
            // `pl_inst_erase`). Always, whatever the constant (the wide side).
            #[cfg(feature = "instrument-faults")]
            let erasures_read = !scope.erasures_ignored;
            #[cfg(not(feature = "instrument-faults"))]
            let erasures_read = true;
            let erases = erasures_read
                && t.get_arg(2).get_args().iter().any(|a| {
                    a.is_of_kind(&k("Lean.Parser.Command.eraseAttr"))
                        && a.get_arg(1).get_id().erase_macro_scopes() == Name::mk_simple("instance")
                });
            if erases {
                out.push(format!(
                    "`attribute [-instance]` on {}",
                    idents(t.get_arg(4)).join(", ")
                ));
            }
            continue;
        }
        if kind == k("Lean.Parser.Command.deriving") {
            // `"deriving " >> optional "noncomputable " >> "instance " >> derivingClasses >>
            // " for " >> sepBy1 term ", "` (`Lean/Parser/Command.lean:334-335`): an instance of
            // each class for each type; harmless only when the class has a user head.
            let classes = derived_classes(t.get_arg(3));
            for c in &classes {
                for ty in t.get_arg(5).get_args().iter().filter(|a| !a.is_atom()) {
                    let locals = Vec::new();
                    let argument = scope.argument_heads() && head_is_user_type(ty, scope, &locals);
                    if !head_is_user_type(c, scope, &locals) && !argument {
                        out.push(format!("`deriving instance` of `{}`", head_text(c)));
                    }
                }
            }
            continue;
        }
        if kind == k("Lean.Parser.Command.classAbbrev") {
            // `declModifiers "class " "abbrev " declId bracketedBinder* (":" term)? ":="
            // withPosition(group(colGe term ","?)*)` (`Init/NotationExtra.lean:296-304`): the
            // macro elaborates `class C … extends D₁, …, Dₙ` (each `toDᵢ` an instance of `Dᵢ`)
            // and `attribute [instance] C.mk` (class `C`, the user's: harmless).
            let mut locals = binder_names(t.get_arg(4));
            locals.extend(scope.var_names.iter().cloned());
            for g in t.get_arg(7).get_args() {
                let parent = g.get_arg(0);
                if !parent.is_missing() && !conclusion_harmless(parent, scope, &locals) {
                    out.push(format!(
                        "the parent `{}` of a `class abbrev`",
                        head_text(parent)
                    ));
                }
            }
            continue;
        }
        stack.extend(t.get_args().iter());
    }
    out
}

/// One declaration: an `instance`, a declaration with the `instance` attribute, the parents
/// of a `class`, the `deriving` clause of a `def`.
fn declaration(stx: &Syntax, scope: &InstanceScope<'_>, out: &mut Vec<String>) {
    let d = stx.get_arg(1);
    let dk = d.get_kind();
    let attr = has_instance_attr(stx.get_arg(0));
    if has_default_instance_attr(stx.get_arg(0)) {
        out.push(format!(
            "the `default_instance` attribute on {}",
            crate::env::context::declared_names(stx)
                .first()
                .map(|n| format!("`{}`", n.name))
                .unwrap_or_else(|| "an instance".to_owned())
        ));
    }
    if dk == k("Lean.Parser.Command.instance") {
        let name = d
            .get_arg(3)
            .get_args()
            .first()
            .map(|id| format!("`{}`", head_text(id)))
            .unwrap_or_default();
        conclusion_of_sig(d.get_arg(4), scope, &format!("instance {name}"), out);
        return;
    }
    let is_class_structure = dk == k("Lean.Parser.Command.structure")
        && d.get_arg(0).is_of_kind(&k("Lean.Parser.Command.classTk"));
    if is_class_structure {
        // The parents of a class: `toParent` projections with the `instance` attribute.
        let mut locals = binder_names(d.get_arg(2));
        locals.extend(scope.var_names.iter().cloned());
        let mut stack = vec![d];
        while let Some(t) = stack.pop() {
            if t.is_of_kind(&k("Lean.Parser.Command.extends")) {
                for p in t.get_arg(1).get_args().iter().filter(|a| !a.is_atom()) {
                    let term = if p.is_of_kind(&k("Lean.Parser.Command.structParent")) {
                        p.get_arg(1)
                    } else {
                        p
                    };
                    if !conclusion_harmless(term, scope, &locals) {
                        out.push(format!("the parent `{}` of a class", head_text(term)));
                    }
                }
                continue;
            }
            stack.extend(t.get_args().iter());
        }
    }
    if dk == k("Lean.Parser.Command.definition") {
        // `optDefDeriving` (`Lean/Parser/Command.lean:220-224`): instances for the defined
        // constant; harmless only when the class has a user head.
        for c in derived_classes(d.get_arg(4).get_args().get(1).unwrap_or(&Syntax::Missing)) {
            if !head_is_user_type(&c, scope, &[]) {
                out.push(format!(
                    "a `deriving` clause of `def` with `{}`",
                    head_text(&c)
                ));
            }
        }
    }
    let derives_for_declared = dk == k("Lean.Parser.Command.structure")
        || dk == k("Lean.Parser.Command.inductive")
        || dk == k("Lean.Parser.Command.classInductive");
    if derives_for_declared && !scope.argument_heads() {
        // `optDeriving` (`Lean/Parser/Command.lean:242-243`, at the end of `inductive`,
        // `classInductive` and `structure`): an instance of each class for the declared type,
        // a user type at an argument position only; harmless only when the class has a user
        // head (S4n's argument rule called every such clause harmless).
        let mut stack = vec![d];
        while let Some(t) = stack.pop() {
            if t.is_of_kind(&k("Lean.Parser.Command.optDeriving")) {
                let classes = t
                    .get_arg(0)
                    .get_args()
                    .get(1)
                    .cloned()
                    .unwrap_or(Syntax::Missing);
                for c in derived_classes(&classes) {
                    if !head_is_user_type(&c, scope, &[]) {
                        out.push(format!(
                            "a `deriving` clause of a type declaration with `{}`",
                            head_text(&c)
                        ));
                    }
                }
                continue;
            }
            stack.extend(t.get_args().iter());
        }
    }
    if attr {
        let label = format!(
            "the `instance` attribute on {}",
            crate::env::context::declared_names(stx)
                .first()
                .map(|n| format!("`{}`", n.name))
                .unwrap_or_else(|| "a declaration".to_owned())
        );
        match d.get_args().iter().find(|a| {
            a.is_of_kind(&k("Lean.Parser.Command.declSig"))
                || a.is_of_kind(&k("Lean.Parser.Command.optDeclSig"))
        }) {
            Some(sig) => conclusion_of_sig(sig, scope, &label, out),
            None => out.push(label),
        }
    }
}

/// The conclusion of a `declSig` / `optDeclSig` (binders, then `typeSpec`).
fn conclusion_of_sig(sig: &Syntax, scope: &InstanceScope<'_>, label: &str, out: &mut Vec<String>) {
    let mut locals = binder_names(sig.get_arg(0));
    locals.extend(scope.var_names.iter().cloned());
    let spec = sig.get_arg(1);
    let spec = if spec.is_of_kind(&k("Lean.Parser.Term.typeSpec")) {
        Some(spec)
    } else {
        spec.get_args()
            .iter()
            .find(|a| a.is_of_kind(&k("Lean.Parser.Term.typeSpec")))
    };
    let harmless = spec.is_some_and(|s| conclusion_harmless(s.get_arg(1), scope, &locals));
    if !harmless {
        let class = spec
            .map(|s| format!("of `{}`", head_text(conclusion(s.get_arg(1)))))
            .unwrap_or_else(|| "without a written type".to_owned());
        out.push(format!(
            "{label} {class} (its class is not shown declared outside the toolchain)"
        ));
    }
}

/// The conclusion of a type: premises (`→`, `∀`, dependent arrows) and parentheses skipped.
fn conclusion(ty: &Syntax) -> &Syntax {
    let mut t = ty;
    loop {
        if t.is_of_kind(&k("Lean.Parser.Term.paren")) {
            t = t.get_arg(1);
        } else if t.is_of_kind(&k("Lean.Parser.Term.arrow"))
            || t.is_of_kind(&k("Lean.Parser.Term.depArrow"))
        {
            t = t.get_arg(2);
        } else if t.is_of_kind(&k("Lean.Parser.Term.forall")) {
            t = t.get_arg(4);
        } else {
            return t;
        }
    }
}

/// Whether the CLASS head of the conclusion of the type `ty` is a type declared outside the
/// toolchain (the module doc gives the argument). Premises (`→`, `∀`, dependent arrows) are
/// skipped, their binders become locals.
fn conclusion_harmless(ty: &Syntax, scope: &InstanceScope<'_>, locals: &[Name]) -> bool {
    let mut locals = locals.to_vec();
    let mut t = ty;
    loop {
        if t.is_of_kind(&k("Lean.Parser.Term.paren")) {
            t = t.get_arg(1);
        } else if t.is_of_kind(&k("Lean.Parser.Term.arrow")) {
            t = t.get_arg(2);
        } else if t.is_of_kind(&k("Lean.Parser.Term.depArrow")) {
            locals.extend(binder_names(t.get_arg(0)));
            t = t.get_arg(2);
        } else if t.is_of_kind(&k("Lean.Parser.Term.forall")) {
            locals.extend(binder_names(t.get_arg(1)));
            t = t.get_arg(4);
        } else {
            break;
        }
    }
    if head_is_user_type(t, scope, &locals) {
        return true;
    }
    if scope.argument_heads() && t.is_of_kind(&k("Lean.Parser.Term.app")) {
        return t
            .get_arg(1)
            .get_args()
            .iter()
            .any(|a| head_is_user_type(a, scope, &locals));
    }
    false
}

/// Whether the head constant of the term (an identifier, an application, `@c`, parentheses)
/// is a type declared outside the toolchain and not a local.
fn head_is_user_type(term: &Syntax, scope: &InstanceScope<'_>, locals: &[Name]) -> bool {
    let mut t = term;
    loop {
        if t.is_of_kind(&k("Lean.Parser.Term.app")) {
            t = t.get_arg(0);
        } else if t.is_of_kind(&k("Lean.Parser.Term.paren"))
            || t.is_of_kind(&k("Lean.Parser.Term.explicit"))
            || t.is_of_kind(&k("Lean.Parser.Command.derivingClass"))
        {
            t = t.get_arg(1);
        } else {
            break;
        }
    }
    if !t.is_ident() {
        return false;
    }
    let id = t.get_id().erase_macro_scopes();
    let first = id.components().first().cloned();
    let local = locals
        .iter()
        .any(|l| l.components().len() == 1 && l.components().first() == first.as_ref());
    !local && (scope.user_type)(&id)
}

/// The text of a term's head for a message.
fn head_text(term: &Syntax) -> String {
    let mut stack = vec![term];
    while let Some(t) = stack.pop() {
        if t.is_ident() {
            return t.get_id().to_string();
        }
        stack.extend(t.get_args().iter().rev());
    }
    "?".to_owned()
}

/// The atomic identifiers among the binders (every identifier of a binder group: names and
/// type parts alike, the wide side for a local).
fn binder_names(binders: &Syntax) -> Vec<Name> {
    let mut out = Vec::new();
    let mut stack = vec![binders];
    while let Some(t) = stack.pop() {
        if t.is_ident() {
            let id = t.get_id().erase_macro_scopes();
            if id.components().len() == 1 {
                out.push(id);
            }
            continue;
        }
        stack.extend(t.get_args().iter());
    }
    out
}

/// The identifiers of a node, as text.
fn idents(stx: &Syntax) -> Vec<String> {
    stx.get_args()
        .iter()
        .filter(|a| a.is_ident())
        .map(|a| format!("`{}`", a.get_id()))
        .collect()
}

/// The classes of a `derivingClasses` list.
fn derived_classes(list: &Syntax) -> Vec<Syntax> {
    list.get_args()
        .iter()
        .filter(|a| !a.is_atom())
        .cloned()
        .collect()
}

/// Whether an `attrInstance` node is the `instance` attribute (`Lean.Parser.Attr.instance`).
fn is_instance_attr(attr_instance: &Syntax) -> bool {
    attr_instance
        .get_arg(1)
        .is_of_kind(&k("Lean.Parser.Attr.instance"))
}

/// Whether an `attrInstance` node is the `default_instance` attribute
/// (`Lean.Parser.Attr.default_instance`, `Lean/Parser/Attr.lean:48`).
fn is_default_instance_attr(attr_instance: &Syntax) -> bool {
    attr_instance
        .get_arg(1)
        .is_of_kind(&k("Lean.Parser.Attr.default_instance"))
}

/// Whether the declaration modifiers carry the `default_instance` attribute.
fn has_default_instance_attr(modifiers: &Syntax) -> bool {
    let mut stack = vec![modifiers];
    while let Some(t) = stack.pop() {
        if t.is_of_kind(&k("Lean.Parser.Term.attrInstance")) && is_default_instance_attr(t) {
            return true;
        }
        stack.extend(t.get_args().iter());
    }
    false
}

/// Whether the declaration modifiers carry the `instance` attribute.
fn has_instance_attr(modifiers: &Syntax) -> bool {
    let mut stack = vec![modifiers];
    while let Some(t) = stack.pop() {
        if t.is_of_kind(&k("Lean.Parser.Term.attrInstance")) && is_instance_attr(t) {
            return true;
        }
        stack.extend(t.get_args().iter());
    }
    false
}
