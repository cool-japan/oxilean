//! **What a command declares, as the tracker records it** (split out of the tracker's module
//! in the sixth run of step S4v, by hand and without a change of behaviour): the constants and
//! namespaces of the declarations of a command (`register_declarations`), and what the
//! predicate of [`crate::env::generated`] needs of the command's text: the namespaces an
//! instance-name generator runs in (rule (b)), the written auxiliary names, the structures
//! with parents and without (rule (a)), and the constants a declaring attribute or command is
//! applied to (rule (f)).

use super::possible::PlainPart;
use super::targets::{followed, without_prefix};
#[cfg(feature = "instrument-faults")]
use super::TrackerFault;
use super::{
    declared_names, decls, full_declared_name, parentless_structure, ContextTracker, DeclaredName,
    ParentlessStructure, StructureLike, TextRead, Visibility,
};
use crate::env::generated::{StoredTactic, TargetSet, TouchedPattern};
use crate::env::names::{each_asked, AskedName, OpenSource, Rounds};
use crate::env::view::mk_private_name;
use crate::name::{Name, NameView};
use crate::parser::OpenDecl;
use crate::syntax::Syntax;
use std::ops::ControlFlow;
use std::sync::{Arc, OnceLock};

/// The open declarations a touched constant is looked up through one by one: the scope's and
/// the possible ones that are not absorbed.
struct TouchedOpens<'a> {
    scope: &'a [OpenDecl],
    plain: Option<PlainPart<'a>>,
}

impl OpenSource for TouchedOpens<'_> {
    fn each_open(
        &mut self,
        round: Option<&Name>,
        visit: &mut dyn FnMut(&OpenDecl) -> ControlFlow<()>,
    ) -> ControlFlow<()> {
        self.scope.iter().try_for_each(&mut *visit)?;
        match self.plain.as_mut() {
            Some(plain) => plain.each_open(round, visit),
            None => ControlFlow::Continue(()),
        }
    }
}

impl ContextTracker {
    /// Step S4t ([`crate::env::generated`], rule (b)): the namespaces in which the command runs
    /// an instance-name generator: an `instance` without a name (`mkInstanceName`,
    /// `Lean/Elab/DeclNameGen.lean:270-278`), a `deriving` clause or command and the delta
    /// deriving (`mkInstName`, `Lean/Elab/Deriving/Util.lean:103-109`; `mkInstanceNameOfType`,
    /// `Lean/Elab/DeclNameGen.lean:291-304`): the current namespace, and for a namespaced
    /// declaration (`structure A.S … deriving C`) the namespace `expandNamespacedDeclaration`
    /// opens around it.
    fn note_instance_generators(&mut self, stx: &Syntax, curr: &Name, declared: &[DeclaredName]) {
        let anonymous_instance = declared.iter().any(|d| d.name.is_anonymous());
        let deriving = has_deriving_node(stx);
        if !anonymous_instance && !deriving {
            return;
        }
        let what = if anonymous_instance {
            "an instance without a name"
        } else {
            "a deriving"
        };
        let mut spaces = vec![curr.clone()];
        for d in declared {
            if let Some(full) = full_declared_name(curr, d) {
                // Before the scopes a macro's template put on it (step S4w, part B, S4w-74). By
                // the source alone, no input shows it: the tracker already runs a declaration
                // `A.S` in the namespace `A`, so the name without its scopes has no other prefix;
                // and the instance of a type with scopes has a fresh name (`mkBaseNameWithSuffix`,
                // `Lean/Elab/DeclNameGen.lean`), which no text can write.
                let pre = full.extract_macro_scopes().name.get_prefix();
                if !spaces.contains(&pre) {
                    spaces.push(pre);
                }
            }
        }
        if let Some(g) = self.decls.generated.as_mut() {
            for ns in &spaces {
                g.note_instance_generator(ns, what);
            }
        }
    }

    /// Step S4v ([`crate::env::generated`], rule (f)): the constants a declaring attribute or
    /// command of the file is applied to, which may be the toolchain's: `attribute [a] c` for
    /// `a` in [`DECLARING_ATTRIBUTES`] (`elabAttr`, `Lean/Elab/Declaration.lean:301-340`),
    /// `deriving instance C for T` (`Lean/Elab/Deriving/Basic.lean`; `DecidableEq` on an
    /// enumeration declares `T.ofNat`, `Lean/Elab/Deriving/DecEq.lean:221-269`) and
    /// `gen_injective_theorems% T` (`Lean/Elab/GenInjective.lean:15`: `C.inj`, `C.injEq` below
    /// the constructors of `T`). The written identifier is resolved by Lean in the scope
    /// (`realizeGlobalConstWithInfos` for the attributes, `elabAttr`,
    /// `Lean/Elab/Declaration.lean:323`; `realizeGlobalConstNoOverloadWithInfo` for the targets
    /// of `deriving instance`, `Lean/Elab/Deriving/Basic.lean:364`, and of
    /// `gen_injective_theorems%`, `Lean/Elab/GenInjective.lean:17`): the candidates of
    /// `resolveGlobalName` without a field access (`filterFieldList`,
    /// `Lean/ResolveName.lean:376-379`, in `realizeGlobalConstCore`,
    /// `Lean/ReservedNameAction.lean:65-67`).
    ///
    /// **The touched set (sixth run of step S4v, finding F1 of the check of the fifth run).**
    /// Every name Lean's resolution can ask for the whole identifier, at every stage and
    /// whatever an earlier stage found ([`crate::env::names::each_asked`], the round
    /// without field accesses; the user name of each private form beside it), and as before
    /// `p ++ id` for each prefix `p` of the current namespace and `N ++ id` for each simple
    /// open declaration `N` (with `_root_` removed). Seventh run (finding F-a1 of the check of
    /// the sixth run): the open declarations and the aliases the enumeration runs over are
    /// the port's AND every one Lean can have besides (`env::context::possible`,
    /// `FileDecls::lean_view`; the `open` module of this directory): the port's own were
    /// built by its stopping resolution and are not Lean's behind a constant Lean refused
    /// (real Lean: `pl_gen_tblopen`, `pl_gen_tblexport`). The enumeration tests the presence
    /// of no constant: the fifth run took the names the port's own stopping resolution asked
    /// and argued that the port stops no earlier than Lean because its set is a lower bound of
    /// Lean's environment. It is not (the port holds constants Lean refused: real Lean,
    /// `pl_gen_touchref`, `pl_gen_touchreftwice`, `pl_gen_touchrefexport`), so the port
    /// stopped at `Q.Glob` where Lean went on to `open N2 (Glob)`. A touched name that is no
    /// constant concludes nothing; a round with field accesses is no target (Lean filters it).
    ///
    /// **Ninth run.** What the open declarations at or below a rewritten definition give is
    /// recorded as a pattern ([`TouchedPattern`]), not name by name: `attribute [local ext]
    /// TensorProduct.ext` in `Mathlib.LinearAlgebra.Dual.Lemmas` stands for up to 2.7 x 10^9
    /// names. The alias table is then read the other way: the alias names the pattern's first
    /// part asks, and their targets, are touched by name.
    fn note_touched_constants(&mut self, stx: &Syntax, curr: &Name) {
        let kind = stx.get_kind();
        let mut targets: Vec<Name> = Vec::new();
        let what;
        if kind == Name::dotted("Lean.Parser.Command.attribute") {
            let names: Vec<String> = stx
                .get_arg(2)
                .get_args()
                .iter()
                .filter_map(attribute_instance_name)
                .filter(|a| DECLARING_ATTRIBUTES.contains(&a.as_str()))
                .collect();
            let Some(first) = names.first() else {
                return;
            };
            what = format!("`attribute [{first}]`");
            idents_below(stx.get_arg(4), &mut targets);
        } else if kind == Name::dotted("Lean.Parser.Command.deriving") {
            what = "`deriving instance`".to_string();
            idents_below(stx, &mut targets);
        } else if kind == Name::dotted("Lean.Parser.Command.genInjectiveTheorems") {
            what = "`gen_injective_theorems%`".to_string();
            idents_below(stx, &mut targets);
        } else {
            return;
        }
        // Seventh run of S4v (finding F-a1): the open declarations and the aliases are the
        // port's and every one Lean may hold besides (`env::context::open`). Ninth run: those
        // that are absorbed are taken as a pattern below, the others one by one.
        let scope = self.open_decls().clone();
        let tables_as_lean = self.tables_as_lean();
        let mut opened: Vec<Name> = scope
            .iter()
            .filter_map(|d| match d {
                OpenDecl::Simple { ns, .. } => Some(ns.clone()),
                OpenDecl::Explicit { .. } => None,
            })
            .collect();
        if !tables_as_lean {
            opened.extend(PlainPart(&self.possible_opens).namespaces().cloned());
        }
        let mut all: Vec<Name> = Vec::new();
        #[cfg(feature = "instrument-faults")]
        let candidates = self.fault != TrackerFault::TouchedCandidatesDropped;
        #[cfg(not(feature = "instrument-faults"))]
        let candidates = true;
        #[cfg(feature = "instrument-faults")]
        let first_hit = self.fault == TrackerFault::TouchedStopsAtFirstHit;
        #[cfg(not(feature = "instrument-faults"))]
        let first_hit = false;
        let asks = candidates && !first_hit;
        // What the absorbed open declarations give (`env::generated`, module `absorbed`).
        let absorbed = self.possible_opens.absorbed();
        let mut patterns: Vec<TouchedPattern> = if tables_as_lean || absorbed.is_empty() {
            Vec::new()
        } else {
            targets
                .iter()
                .map(|id| TouchedPattern {
                    id: id.clone(),
                    privates: if asks {
                        self.decls.private_modules()
                    } else {
                        Vec::new()
                    },
                    set: absorbed.clone(),
                    targets: None,
                })
                .collect()
        };
        if asks {
            // The user name of a private name the identifier itself completes is no part of its
            // pattern.
            all.extend(
                patterns
                    .iter()
                    .filter_map(TouchedPattern::completed_private_user),
            );
            // The targets that are kept as a set are touched as one, below.
            let view = self.decls.lean_view_listed(tables_as_lean);
            let mut round: Vec<Name> = Vec::new();
            for id in &targets {
                let mut keep = |a: AskedName| {
                    round.push(a.name);
                    ControlFlow::Continue(())
                };
                let mut opens = TouchedOpens {
                    scope: &scope,
                    plain: (!tables_as_lean).then_some(PlainPart(&self.possible_opens)),
                };
                each_asked(&view, curr, &mut opens, id, Rounds::Whole, &mut keep);
            }
            // What the deferred `open N (x)` keep as sets (module `deferred`): `c ++ r` for `id =
            // x ++ r` and every target `c` of `x`.
            let mut opened_sets: Vec<TargetSet> = Vec::new();
            // An identifier that ends in a number is not resolved (`each_asked`).
            let is_resolved = |id: &&Name| {
                let of = id.extract_macro_scopes().name;
                matches!(of.view(), NameView::Str(..))
            };
            if !tables_as_lean {
                for id in targets.iter().filter(is_resolved) {
                    for (to, set) in PlainPart(&self.possible_opens).sets(id) {
                        let rest = without_prefix(id, &to).unwrap_or_default();
                        #[cfg(feature = "instrument-faults")]
                        let rest = if self.fault == TrackerFault::OpenSetRestDropped {
                            Name::anonymous()
                        } else {
                            rest
                        };
                        // Many `open N (x)` can have the same targets.
                        let set = set.followed_by(&rest);
                        if !opened_sets.contains(&set) {
                            opened_sets.push(set);
                        }
                    }
                }
            }
            // The aliases of the names only a pattern stands for: their targets, and the
            // targets of those, are touched by name; and the targets of every alias that has
            // them as a set, as a pattern (step S4w, `super::targets`).
            let (targets, sets) =
                followed(&self.decls, tables_as_lean, round.clone(), true, &|k| {
                    patterns.iter().any(|p| p.asks(k)) || opened_sets.iter().any(|s| s.holds(k))
                });
            round.extend(targets);
            for set in sets.into_iter().chain(&opened_sets) {
                patterns.push(TouchedPattern::of_targets(set));
            }
            for name in round {
                if crate::command::names::is_private_name(&name) {
                    all.push(crate::command::names::private_to_user_name(&name));
                }
                all.push(name);
            }
        }
        #[cfg(feature = "instrument-faults")]
        if first_hit {
            for id in &targets {
                all.extend(crate::env::names::resolution_candidates(
                    &self.decls,
                    curr,
                    self.open_decls(),
                    id,
                ));
            }
        }
        for id in &targets {
            let id = id.replace_prefix(&Name::mk_simple("_root_"), &Name::anonymous());
            let mut p = curr.clone();
            loop {
                all.push(p.append(&id));
                if p.is_anonymous() {
                    break;
                }
                p = p.get_prefix();
            }
            for n in &opened {
                all.push(n.append(&id));
            }
        }
        if let Some(g) = self.decls.generated.as_mut() {
            for c in &all {
                g.note_touched(c, &what);
            }
            #[cfg(feature = "instrument-faults")]
            let kept = self.fault != TrackerFault::TouchedPatternsDropped;
            #[cfg(not(feature = "instrument-faults"))]
            let kept = true;
            for p in patterns.into_iter().filter(|_| kept) {
                g.note_touched_pattern(p, &what);
            }
        }
    }

    /// Step S4t ([`crate::env::generated`], rule (a)'s narrowing): the auxiliary names the
    /// command's text gives below a constant, which Lean declares and the port does not enter:
    /// the name of every `let rec` and `where` declaration (`letRecDecl`,
    /// `Lean/Parser/Term.lean:839-844, 864-865`: `letDecl`'s `letIdDecl` / `letEqnsDecl`, whose
    /// `letId` holds the `binderIdent`, `:568-601`; Lean names it `declName ++ id`,
    /// `Lean/Elab/LetRec.lean:50`) and of every named parent (`structParent`,
    /// `Lean/Parser/Command.lean:306-307`: `extends h : P` declares the projection `S.h`).
    ///
    /// Also the structures whose fields Lean flattens from parents (a declaration with an
    /// `extends` clause, and Mathlib's `class abbrev`, which expands to a `class` with
    /// parents): `checkIfShadowingStructureField` (`Lean/Elab/DeclModifiers.lean:256-264`,
    /// called by `mkDeclName`) refuses `S.X` for every field `X` of
    /// `getStructureFieldsFlattened`, the inherited ones included, which the port does not
    /// enter (fixture `pl_gen_inherit`); and the computed fields of an inductive
    /// (`computedField`, `Lean/Parser/Command.lean:244-245`; `declName ++ fieldId`,
    /// `Lean/Elab/MutualInductive.lean:1643`).
    fn note_written_aux_names(&mut self, stx: &Syntax, curr: &Name, declared: &[DeclaredName]) {
        static KINDS: OnceLock<[Name; 4]> = OnceLock::new();
        let kinds = KINDS.get_or_init(|| {
            [
                Name::dotted("Lean.Parser.Term.letRecDecl"),
                Name::dotted("Lean.Parser.Command.structParent"),
                Name::dotted("Lean.Parser.Command.computedField"),
                Name::dotted("Lean.Parser.Command.extends"),
            ]
        });
        let mut found: Vec<Name> = Vec::new();
        let mut extends = false;
        let mut stack = vec![stx];
        while let Some(t) = stack.pop() {
            let kind = t.get_kind();
            let id = if kind == kinds[0] {
                // letRecDecl: docComment?, attributes?, letDecl, suffix; letDecl: the declaration;
                // its first child the `letId` node (a pattern declaration: the pattern's first
                // child, wider than Lean, never narrower).
                Some(t.get_arg(2).get_arg(0).get_arg(0).get_arg(0))
            } else if kind == kinds[1] {
                Some(t.get_arg(0).get_arg(0))
            } else if kind == kinds[2] {
                Some(t.get_arg(1))
            } else {
                extends |= kind == kinds[3];
                None
            };
            if let Some(id) = id.filter(|id| id.is_ident()) {
                found.push(id.get_id().clone());
            }
            if kind == kinds[0] {
                found.extend(self.let_rec_iff(t));
            }
            stack.extend(t.get_args().iter());
        }
        let extending: Vec<Name> = declared
            .iter()
            .filter(|d| match d.structure_like {
                StructureLike::ClassAbbrev => true,
                StructureLike::Type => extends,
                StructureLike::No => false,
            })
            .filter_map(|d| full_declared_name(curr, d))
            .collect();
        // Step S4v, entry 4: a structure without parents (rule (a)'s closed list).
        #[cfg(feature = "instrument-faults")]
        let parentless_off = self.fault == TrackerFault::ParentlessWithoutCondition;
        #[cfg(not(feature = "instrument-faults"))]
        let parentless_off = false;
        let parentless: Vec<(Name, ParentlessStructure)> = match parentless_structure(stx) {
            Some(mut p) => {
                if parentless_off {
                    p = ParentlessStructure::default();
                }
                declared
                    .iter()
                    .filter(|d| d.structure_like == StructureLike::Type)
                    .filter_map(|d| full_declared_name(curr, d))
                    .filter(|n| !self.refused_as_declared(n))
                    // Third run: a structure whose own name Lean may have generated gets no
                    // closed list (Lean may have refused it and hold the generator's
                    // constant, as the inductive type `T.below` of an inductive predicate
                    // `T` with constructors of its own; fixture `pl_gen_refparentless`).
                    .filter(|n| !self.decls.generated_constant_in_doubt(n))
                    .map(|n| (n, p))
                    .collect()
            }
            None => Vec::new(),
        };
        // The planted fault leaves out the written names and the extending set only: without the
        // parentless set the level above a `where` name would be in doubt for its own reason
        // and hide the fault (`pl_gen_free`: `S.f.Go` below the structure `S`).
        #[cfg(feature = "instrument-faults")]
        let (found, extending) = if self.fault == TrackerFault::WrittenAuxDropped {
            (Vec::new(), Vec::new())
        } else {
            (found, extending)
        };
        if let Some(g) = self.decls.generated.as_mut() {
            for n in &found {
                g.note_written_aux(n);
            }
            for n in &extending {
                g.note_extending(n);
            }
            for (n, p) in &parentless {
                g.note_parentless(n, *p);
            }
        }
    }

    /// The `x_iff` an attribute of the `let rec` or `where` declaration `x` can declare beside it
    /// (`t`: a `letRecDecl`): `@[ext]` on a theorem adds it (`realizeExtIffTheorem`,
    /// `Lean/Elab/Tactic/Ext.lean`; real Lean: `pl_gen_letrecext`, `pl_gen_letrecextup`,
    /// `pl_gen_letrecextvar`, `pl_gen_letrecextimp`). No other attribute of the toolchain declares
    /// a constant beside its target ([`DECLARING_ATTRIBUTES`]); which attribute it is is not read
    /// (a macro can give it): any attribute counts.
    fn let_rec_iff(&self, t: &Syntax) -> Option<Name> {
        #[cfg(feature = "instrument-faults")]
        if self.fault == TrackerFault::LetRecIffFree {
            return None;
        }
        let id = t.get_arg(2).get_arg(0).get_arg(0).get_arg(0);
        if t.get_arg(1).is_none() || !id.is_ident() {
            return None;
        }
        let name = id.get_id().erase_macro_scopes();
        let last = name.last_str()?;
        Some(Name::mk_str(&name.get_prefix(), &format!("{last}_iff")))
    }

    /// **The tactics a command stores for later declarations** (step S4v, eighth run, findings
    /// R2A-2 and R2A-3 of its second check). The tactic of `(h : T := by tac)` and of a
    /// structure's field `h : T := by tac` (`binderTactic`) is kept as syntax and elaborated in
    /// the declaration that USES the parameter (`Lean/Elab/App.lean:827-854`,
    /// `Lean/Elab/StructInst.lean:1137`), of this file or of an importer: a `let rec` of it is a
    /// constant below that declaration, whose text shows nothing. `Template`: the tactic stands
    /// in a macro's template. A type that writes `autoParam` as an identifier, with a syntax
    /// constant of its own, is user code in force already (rule E: `pl_gen_autodef`). A
    /// quotation by its KIND, here and in the two readers below ([`Syntax::is_toolchain_quot`];
    /// step S4w, part B, entry S4w-62): the content of a node that a user's `notation (name
    /// := X.quot)` makes is elaborated where it stands (real Lean: `p11_quot_lean`).
    fn stored_tactic_of(&self, stx: &Syntax) -> StoredTactic {
        #[cfg(feature = "instrument-faults")]
        if self.fault == TrackerFault::StoredTacticsIgnored {
            return StoredTactic::None;
        }
        let [_, declaration, binder_tactic] = let_rec_kinds();
        let own =
            stx.is_of_kind(declaration) || crate::command::pdef::vars::declares_variables(stx);
        let mut found = StoredTactic::None;
        let mut stack = vec![(stx, false)];
        while let Some((t, quoted)) = stack.pop() {
            let quoted = quoted || t.is_toolchain_quot();
            if t.is_of_kind(binder_tactic) {
                found = found.max(if own && !quoted {
                    StoredTactic::Written
                } else {
                    StoredTactic::Template
                });
            }
            stack.extend(t.get_args().iter().map(|a| (a, quoted)));
        }
        found
    }

    /// Whether the declaration `stx` may hand the text of a `let rec` over to a stored tactic: a
    /// template with one is known, and a macro may move parts of the text (in a structure: any
    /// part, its `rewrites` speak of the parents alone). Real Lean: `pl_gen_autotempl`.
    fn hands_over(&self, declared: &[DeclaredName], rewritten: bool) -> bool {
        #[cfg(feature = "instrument-faults")]
        if self.fault == TrackerFault::StoredTacticsIgnored {
            return false;
        }
        let template = self
            .decls
            .generated
            .as_ref()
            .is_some_and(|g| g.stored_tactic() == StoredTactic::Template);
        let structure = |d: &DeclaredName| d.structure_like != StructureLike::No;
        template && (rewritten || declared.iter().any(structure))
    }

    /// **The `let rec` declarations below no declaration of the text** (step S4v, eighth run).
    /// The binders of a `variable` command are elaborated where `getDeclName?` is `none`, so each
    /// `let rec x` in one is named `x` (`Lean/Elab/LetRec.lean:50`), and the definition that comes
    /// next elaborates the binders again and lifts it (`letRecsToLift`,
    /// `Lean/Elab/MutualDef.lean:1409`): a constant of the ROOT namespace, whatever the current
    /// one (real Lean: `pl_gen_varletrec`). The names of nested ones lie below.
    ///
    /// A macro can make the `let rec` too (the third fix round). Every `letRecDecl` node a macro
    /// gives comes from a text: from its use in the command, or from a quotation, of this command
    /// or of an earlier one, of the file or of an import (one that other code builds is user code
    /// in force, rule E). So every quotation is read where it stands:
    /// - its `let rec x` with a written name: `x` is recorded, for templates without hygiene
    ///   (`pl_gen_varhyg`, `pl_gen_varhygimp`);
    /// - its `let rec` whose name is an antiquotation (`$x`, `$(mkIdent …)`): the anonymous name
    ///   is recorded, the mark that a macro can give any name
    ///   ([`crate::env::generated::GeneratedDoubt::let_rec_of_any_name`]). While the mark holds,
    ///   every command below a `variable` command whose binders a macro can rewrite puts EVERY
    ///   name in doubt (`pl_gen_varcode`, `pl_gen_varhyg2`, `pl_gen_varrecimp`). It is asked at
    ///   each command, not at the `variable` alone: a definition elaborates the binders again,
    ///   with the rules in force there (`pl_gen_varlate`, `pl_gen_varlateimp`).
    ///
    /// A quotation in a `declaration` sets no mark: a function with a quotation is code, whose
    /// use as a macro is user code in force.
    ///
    /// The `let rec` of a stored tactic ([`Self::stored_tactic_of`]) is recorded too: it lies
    /// below whatever declaration uses the parameter, or in the root namespace when a binder of a
    /// `variable` command does (`pl_gen_autorec`). `hands_over`: so may any `let rec` of this
    /// text. While a stored tactic is known, a recorded name is in doubt below EVERY name, and
    /// with the mark every name is (`GeneratedDoubt::below_variable_let_rec`; `pl_gen_autopar`,
    /// `pl_gen_autoparup`, `pl_gen_autoparimp`, `pl_gen_autofield`, `pl_gen_autovar`,
    /// `pl_gen_autohyg`).
    fn note_variable_let_recs(&mut self, stx: &Syntax, hands_over: bool) {
        #[cfg(feature = "instrument-faults")]
        if self.fault == TrackerFault::VariableLetRecsDropped {
            return;
        }
        let [let_rec, declaration, binder_tactic] = let_rec_kinds();
        #[cfg(feature = "instrument-faults")]
        let stored_read = self.fault != TrackerFault::StoredTacticsIgnored;
        #[cfg(not(feature = "instrument-faults"))]
        let stored_read = true;
        let variable = crate::command::pdef::vars::declares_variables(stx);
        let is_declaration = stx.is_of_kind(declaration);
        let mut found: Vec<Name> = Vec::new();
        // A declaration's own `let rec` lies below it (`note_written_aux_names`); that of any
        // other command that is no `variable` (a `notation`, …) is a macro's template.
        let mut stack = vec![(stx, !is_declaration && !variable, variable || hands_over)];
        while let Some((t, template, moved)) = stack.pop() {
            let template = template || t.is_toolchain_quot();
            let moved = moved || (stored_read && t.is_of_kind(binder_tactic));
            if t.is_of_kind(let_rec) && (template || moved) {
                let id = t.get_arg(2).get_arg(0).get_arg(0).get_arg(0);
                if id.is_ident() {
                    found.push(id.get_id().erase_macro_scopes());
                    found.extend(self.let_rec_iff(t));
                } else if template && !is_declaration {
                    found.push(Name::anonymous());
                }
            }
            stack.extend(t.get_args().iter().map(|a| (a, template, moved)));
        }
        if let Some(g) = self.decls.generated.as_mut() {
            for n in &found {
                g.note_variable_let_rec(n);
            }
        }
        // The macros of the binders: what they bind is hidden from the headers after it.
        let rewrites = |t: &Self| {
            let expander = t.expander.as_ref()?;
            expander.rewrites(stx, TextRead::Definition)
        };
        if variable && rewrites(self).is_some() {
            Arc::make_mut(&mut self.head_mut().variables).hidden = true;
        }
        // What they name is any name while the mark holds. Asked at every command below a
        // `variable`, because each definition elaborates the binders again, with the rules in
        // force there.
        let marked = self
            .decls
            .generated
            .as_ref()
            .is_some_and(|g| g.let_rec_of_any_name());
        let variables = &self.head().variables;
        if !marked || variables.is_empty() {
            return;
        }
        let why = if variables.hidden {
            Some("a macro or elaborator from outside the toolchain in its binders".to_string())
        } else {
            rewrites(self)
        };
        if let (Some(why), Some(g)) = (why, self.decls.generated.as_mut()) {
            g.note_rewritten(
                &Name::anonymous(),
                &format!("a macro in a `variable` command can name a `let rec`: {why}"),
            );
        }
    }

    /// **The declaration names a term sets** (step S4v, eighth run, found by its second fix
    /// round): `with_decl_name% N e` elaborates `e` below the declaration name `N`
    /// (`elabWithDeclName`, `Lean/Elab/BuiltinTerm.lean:269-273`; `?N`: below the current
    /// namespace, which a namespaced declaration opens), so a `let rec go` in `e` is the constant
    /// `N.go` and a matcher is `N.match_1`, whatever the definition is called and whether or not
    /// `N` is a constant (real Lean: `pl_gen_declname`, `pl_gen_declnamens`,
    /// `pl_gen_declnameimp`). Every name below `N` is in doubt from here on, and `N` and the
    /// names above it may be namespaces. In a quotation, or in a command that is no declaration
    /// (`notation`, `macro`, …), the name is the macro's use's: then every name is in doubt
    /// (the anonymous root; `pl_gen_declnamemac`). `?N` in a stored tactic, or in a text a macro
    /// can hand over to one, lies in the namespace of the use: every name as well
    /// (`pl_gen_autodecl`).
    fn note_declaration_name_terms(
        &mut self,
        stx: &Syntax,
        curr: &Name,
        declared: &[DeclaredName],
        hands_over: bool,
    ) {
        #[cfg(feature = "instrument-faults")]
        if self.fault == TrackerFault::DeclNameTermIgnored {
            return;
        }
        if self.decls.generated.is_none() {
            return;
        }
        static KINDS: OnceLock<[Name; 2]> = OnceLock::new();
        let [with_decl_name, declaration] = KINDS.get_or_init(|| {
            [
                Name::dotted("Lean.Parser.Term.withDeclName"),
                Name::dotted("Lean.Parser.Command.declaration"),
            ]
        });
        let root = Name::mk_simple("_root_");
        let mut found: Vec<Name> = Vec::new();
        let [_, _, binder_tactic] = let_rec_kinds();
        #[cfg(feature = "instrument-faults")]
        let stored_read = self.fault != TrackerFault::StoredTacticsIgnored;
        #[cfg(not(feature = "instrument-faults"))]
        let stored_read = true;
        let mut stack = vec![(stx, !stx.is_of_kind(declaration), hands_over)];
        while let Some((t, quoted, moved)) = stack.pop() {
            let quoted = quoted || t.is_toolchain_quot();
            let moved = moved || (stored_read && t.is_of_kind(binder_tactic));
            if t.is_of_kind(with_decl_name) {
                let id = t.get_arg(2);
                if quoted || !id.is_ident() || (moved && !t.get_arg(1).is_none()) {
                    found.push(Name::anonymous());
                } else {
                    let id = id
                        .get_id()
                        .erase_macro_scopes()
                        .replace_prefix(&root, &Name::anonymous());
                    let mut above = vec![id.clone()];
                    let mut p = id.get_prefix();
                    while !p.is_anonymous() {
                        above.push(p.clone());
                        p = p.get_prefix();
                    }
                    // The namespaces the name can lie in: the current one and those a
                    // namespaced declaration opens in it.
                    let mut bases = vec![curr.clone()];
                    if t.get_arg(1).is_none() {
                        bases = vec![Name::anonymous()];
                    } else {
                        for full in declared.iter().filter_map(|d| full_declared_name(curr, d)) {
                            let mut p = full.get_prefix();
                            while !p.is_anonymous() {
                                bases.push(p.clone());
                                p = p.get_prefix();
                            }
                        }
                    }
                    for base in &bases {
                        found.extend(above.iter().map(|n| base.append(n)));
                    }
                }
            }
            stack.extend(t.get_args().iter().map(|a| (a, quoted, moved)));
        }
        if let Some(g) = self.decls.generated.as_mut() {
            for n in &found {
                g.note_rewritten(
                    n,
                    "`with_decl_name%` makes the constants of its term below it",
                );
            }
        }
    }

    /// **Whether the text of the declaration `stx` need not be what Lean elaborates** (step S4v,
    /// eighth run, findings A-M1 and A-M2 of its check), as far as the names it makes depend on
    /// it (the text of `stx`, not that of a tactic it runs for an `autoParam`:
    /// [`Self::stored_tactic_of`]). Lean expands the macros in force in every term it elaborates. A `let rec` a macro makes
    /// is a constant below the definition (`declName ++ x`, `Lean/Elab/LetRec.lean:50`), under a
    /// name the use, the template or code gives; only `Lean/Elab/MutualDef.lean` lifts them, so
    /// nothing below a structure or an inductive type comes from one. A parent of a structure is
    /// elaborated by `Term.elabType` (`Lean/Elab/Structure.lean:876`), so a rule can make it
    /// another structure. The toolchain's own macros write no `let rec` of their own: the three
    /// quotations with one (`Init/Tactics.lean:993`, `Lean/Elab/Binders.lean:475`,
    /// `Lean/Elab/BuiltinDo/Let.lean:225`) carry the written declaration.
    fn text_rewritten(&self, stx: &Syntax, declared: &[DeclaredName]) -> Option<String> {
        #[cfg(feature = "instrument-faults")]
        if self.fault == TrackerFault::RewrittenTextRead {
            return None;
        }
        self.decls.generated.as_ref()?;
        let read = if declared
            .iter()
            .any(|d| d.structure_like == StructureLike::No)
        {
            TextRead::Definition
        } else {
            TextRead::Parents
        };
        // Asked of every command that reaches here: the expander also follows what the earlier
        // parts of one command added.
        self.expander.as_ref()?.rewrites(stx, read)
    }

    /// Step S4v (point 3 of the second run): in mode N (the predicate of
    /// [`crate::env::generated`] set), Lean refuses a declaration named `full` because the
    /// name, its private form or (for a private one) its user name exists
    /// (`checkNotAlreadyDeclared`, `Lean/Elab/DeclModifiers.lean:29-50`). Fixtures
    /// `pl_gen_refstruct`, `pl_gen_refwhere`, `pl_gen_refderiv` (real Lean: the members, the
    /// `where` auxiliaries and the derived instances of a refused declaration never exist).
    ///
    /// Sixth run of S4v (point 3), corrected in the seventh (finding B1-F1): the refusal is
    /// certain only where a module of the TOOLCHAIN declares the name (`pl_gen_redeclimp`;
    /// `FileDecls::is_certain`). A constant the port entered from text, of the FILE or of the
    /// summary of a module outside the toolchain (`pl_gen_sumredecl`: the module compiled
    /// under `#guard_msgs` and Lean holds no such constant), is held by the port whether
    /// Lean accepted its declaration or refused it, and after a
    /// refused first declaration Lean ACCEPTS the second and holds its members (real Lean:
    /// `pl_gen_redecl`: the first `structure X` has a field written twice, the second brings
    /// the field `X.Glob`, which Lean then refuses as a declaration name). The text does not
    /// tell that file from `pl_gen_refstruct`, where Lean refuses the second: a hit on a
    /// constant of the file is recorded as the named gap
    /// ([`crate::env::generated::DoubtRule::Redeclared`]) and nothing of the declaration
    /// enters (the state after it is not claimed). A file Lean accepts declares no name
    /// twice, and this function is asked once per declaration of a leaf command
    /// (`register_declarations`, before the name enters), so the gap costs nothing on a
    /// valid file.
    fn refused_as_declared(&self, full: &Name) -> bool {
        let Some((held, certain)) = self.standing_declaration(full) else {
            return false;
        };
        if !certain {
            self.decls.record_redeclared(
                full,
                &held,
                crate::env::generated::AbsentSite::Declaration,
            );
        }
        true
    }

    /// The declaration that stands under the declared name `full` (itself, its user form or
    /// its private form), and whether it CERTAINLY stands: the lookups and conditions of
    /// [`ContextTracker::refused_as_declared`], which records nothing here (step S4w, part 3e,
    /// rule R-3e-1: `elab_mutual` asks every element of a block before any is registered).
    pub(super) fn standing_declaration(&self, full: &Name) -> Option<(Name, bool)> {
        #[cfg(feature = "instrument-faults")]
        if self.fault == TrackerFault::RefusedDeclarationsEntered {
            return None;
        }
        self.decls.generated.as_ref()?;
        // A name the tracker did not read (anonymous once the macro scopes are erased: the
        // identifier of a declaration inside a macro's expansion that is no written name) is
        // not asked: a hit on it is no hit on a declaration name (as in the landed step).
        if full.extract_macro_scopes().name.is_anonymous() {
            return None;
        }
        use crate::env::names::Declarations;
        let user = crate::command::names::private_to_user_name(full);
        let private = mk_private_name(&self.decls.main_module, &user);
        let held = [user, private]
            .into_iter()
            .find(|n| self.decls.contains_decl(n))?;
        // Seventh run of S4v (finding B1-F1): certain only where a module of the toolchain
        // declares the name; a constant of the file or of the summary of a module read from
        // its text is doubtful (`FileDecls::is_certain`).
        #[cfg(feature = "instrument-faults")]
        let summaries_certain = self.fault == TrackerFault::SummaryConstantsCertain
            && !self.decls.is_own(&held)
            && self.decls.contains(&held);
        #[cfg(not(feature = "instrument-faults"))]
        let summaries_certain = false;
        let certain = summaries_certain || self.decls.is_certain(&held);
        Some((held, certain))
    }

    /// **The one place a constant of the file enters** (step S4v, eighth run, finding B-F1 of the
    /// check of the seventh): of a name the port holds already, from this file or a loaded
    /// module, one of the two declarations is not Lean's, and the text does not say which. What
    /// the port derived from the first (its kind, its structure record, its place among the
    /// structures without parents) says nothing about the constant Lean holds, so it is
    /// forgotten for good ([`crate::env::generated::GeneratedDoubt::note_entered_again`]). Real
    /// Lean: `pl_gen_memberlate` (a refused `structure T.c`, then the constructor `T.c`),
    /// `pl_gen_memberlateimp` (the same across an import), `pl_gen_memberfield` (a field).
    fn enter_const(&mut self, name: Name, protected: bool) {
        if self.decls.is_declared(&name) {
            if let Some(g) = self.decls.generated.as_mut() {
                g.note_entered_again(&name);
            }
        }
        self.decls.own.add_const(name, protected);
    }

    /// The namespaces the declarations of a command register (and those of the declarations
    /// a syntax-defining command adds), and the constants it declares (`mkDeclName`: the full
    /// name, `mkPrivateName env n` for a `private` one).
    pub(super) fn register_declarations(&mut self, stx: &Syntax) {
        let curr = self.curr_namespace().clone();
        let exporting = self.head().scope.is_public;
        let is_module = self.decls.is_module;
        #[cfg(feature = "instrument-faults")]
        let is_module = is_module && self.fault != TrackerFault::OwnRegularPublic;
        let mut names = Vec::new();
        let mut declared = declared_names(stx);
        if stx.is_of_kind(super::decls::initialize_kind()) {
            // `elabInitialize` makes `def initFn` and then `opaque N : T`, a declaration that
            // `expandNamespacedDeclaration` refuses for some names below `_root_` (step S4w,
            // part B, entry S4w-72): `initFn` stands, `N` does not enter.
            if let Some(issue) = declared
                .first()
                .and_then(|d| super::decls::refused_root_name(&d.name))
            {
                declared.clear();
                self.effects.issues.push(issue);
            }
        }
        // Mode G (no predicate) computes nothing for it.
        let label = if self.decls.generated.is_some() {
            command_label(stx)
        } else {
            String::new()
        };
        let rewrites = self.text_rewritten(stx, &declared);
        if self.decls.generated.is_some() {
            if crate::command::pdef::vars::declares_variables(stx) {
                Arc::make_mut(&mut self.head_mut().variables).read(stx);
            }
            self.read_universes(stx);
            // The elements of a block are asked together, before the first enters.
            if self.mutual.is_none() {
                self.refused_by_text(std::slice::from_ref(stx));
            }
            let hands_over = self.hands_over(&declared, rewrites.is_some());
            self.note_joined_scoped_names(stx, &curr, &declared, rewrites.is_some());
            self.note_variable_let_recs(stx, hands_over);
            self.note_instance_generators(stx, &curr, &declared);
            self.note_written_aux_names(stx, &curr, &declared);
            self.note_declaration_name_terms(stx, &curr, &declared, hands_over);
            self.note_touched_constants(stx, &curr);
        }
        for mut d in declared {
            // Eighth run (finding R1b-F1 of its check): an element of a `mutual` block is no
            // command, so `expandNamespacedDeclaration` does not run on it; the namespaces of
            // its name are those `registerNamePrefixes` registers (`Lean/AddDecl.lean:59-72`:
            // none when the last component starts with `_`; real Lean: `pl_gen_mutunder`).
            #[cfg(feature = "instrument-faults")]
            let element =
                self.mutual.is_some() && self.fault != TrackerFault::BlockElementNamespaces;
            #[cfg(not(feature = "instrument-faults"))]
            let element = self.mutual.is_some();
            if element {
                d.namespaced = false;
            }
            // Step S4v (point 3 of the second run): `checkNotAlreadyDeclared`
            // (`Lean/Elab/DeclModifiers.lean:29-50`, through `mkDeclName`) refuses a declaration
            // whose name exists: nothing of it enters (its members, its namespaces). Mode N
            // only (the declaration set of mode G is not the environment before the command).
            if full_declared_name(&curr, &d).is_some_and(|full| self.refused_as_declared(&full)) {
                continue;
            }
            self.registration
                .namespaces_of(&curr, &d, &mut |n| names.push(n.clone()));
            if let Some(full) = full_declared_name(&curr, &d) {
                let main = &self.decls.main_module;
                let private = |n: Name, p: bool| if p { mk_private_name(main, &n) } else { n };
                let visibility = if d.private {
                    Visibility::Private
                } else if d.public {
                    Visibility::Public
                } else {
                    Visibility::Regular
                };
                let is_private = !visibility.is_inferred_public(exporting, is_module);
                // A member is `parent ++ m` with the member's own `applyVisibility` under
                // `withExporting (isExporting := !isPrivateName parent)`
                // (`Lean/Elab/Inductive.lean`, lines 35 and 79; `Lean/Elab/Structure.lean`,
                // lines 237-241, 282, 389, 424): private when the parent is, else when `private`.
                let members: Vec<(Name, bool)> = d
                    .members
                    .iter()
                    .map(|m| {
                        let p = is_private || m.private;
                        (private(full.append(&m.name), p), m.protected)
                    })
                    .collect();
                let constant = private(full, is_private);
                // Step S4v, fourth run: a declaration that brings members concludes their
                // presence from its own name having been accepted. Lean refuses it at
                // `mkDeclName` where the name was generated, is reserved or is an inherited
                // field (`Lean/Elab/DeclModifiers.lean:29-55, 256-264`), and then none of the
                // members exists (real Lean: `pl_gen_trkfield`, `pl_gen_trkrec`,
                // `pl_gen_trkreserved`): the name is asked as a declaration name, a hit is
                // the named gap. A declaration without members is not asked here (its name
                // enters; where Lean refuses it, e.g. an inherited field, Lean holds no
                // constant of that name and the port holds one: open, the README's list).
                if !members.is_empty() {
                    self.decls
                        .record_absent(&constant, crate::env::generated::AbsentSite::Declaration);
                }
                // Lean refuses a definition above a constant `f.eq_1`, and with it the definition that
                // holds the function `f` of a `let rec` (`FileDecls::companion_doubt`; entry S4w-101
                // of step S4w, part B; real Lean: `p11_doubt_eq_1_plain`, `p11_doubt_eq_1_let_rec`):
                // it hides nothing then.
                if super::decls::adds_a_definition(stx) {
                    use crate::env::names::Declarations;
                    let held = |n: &Name| self.decls.contains(n);
                    let recurs =
                        element || rewrites.is_some() || may_name_itself(stx, &constant, &held);
                    self.decls.record_companion(&constant, recurs);
                    for function in let_rec_functions(stx, &constant) {
                        self.decls.record_companion(&function, true);
                        // The private form it has in a module (`Lean/Elab/LetRec.lean:52-53`).
                        if is_module {
                            let user = crate::command::names::private_to_user_name(&function);
                            let function = mk_private_name(main, &user);
                            self.decls.record_companion(&function, true);
                        }
                    }
                }
                // A name Lean may have generated: Lean may have refused this declaration and
                // hold the generator's constant instead, of an unknown kind (no kind then).
                let kind_known = !self.decls.generated_constant_in_doubt(&constant);
                // Third run of S4v, item 2: the record of a structure whose parents the
                // port can follow (`structs.rs`), under the same condition as the kind.
                let (structure, no_record) =
                    if d.structure_like != StructureLike::Type || self.decls.generated.is_none() {
                        (None, None)
                    } else if kind_known {
                        match self.structure_record(stx, rewrites.as_deref()) {
                            Ok(record) => (Some(record), None),
                            Err(why) => (None, Some(why)),
                        }
                    } else {
                        let why = "Lean may have generated a constant of this name";
                        (None, Some(why.to_string()))
                    };
                if let Some(g) = self.decls.generated.as_mut() {
                    // Third run of S4v, item 1: the kind of the declaration's own constant
                    // (not of its members), for rule (a)'s list per kind.
                    if let Some(kind) = crate::env::generated::DeclKind::of_declaration_kind(&label)
                        .filter(|_| kind_known)
                    {
                        g.note_kind(&constant, kind);
                    }
                    if let Some((record, conditional)) = structure {
                        if !record.parents.is_empty() {
                            g.note_conditional_members(&constant, conditional);
                        }
                        g.note_structure(&constant, record);
                    }
                    if let Some(why) = no_record {
                        g.note_no_record(&constant, why);
                    }
                    if let Some(why) = rewrites
                        .as_ref()
                        .filter(|_| d.structure_like == StructureLike::No)
                    {
                        g.note_rewritten(&constant, why);
                    }
                    g.note_declarer(&constant, &label);
                    for (m, _) in &members {
                        g.note_declarer(m, &label);
                    }
                }
                self.enter_const(constant, d.protected);
                for (m, protected) in members {
                    self.enter_const(m, protected);
                }
            }
        }
        #[cfg(feature = "instrument-faults")]
        let keep_root = self.fault == TrackerFault::SyntaxRootKept;
        #[cfg(not(feature = "instrument-faults"))]
        let keep_root = false;
        decls::syntax_prefixes_with(stx, &curr, keep_root, &mut |n| names.push(n.clone()));
        if let Some((constant, visibility)) = decls::syntax_declared_constant(stx, &curr, keep_root)
        {
            // `elabSyntaxAbbrev` (`Lean/Elab/Syntax.lean`, lines 487-494) and the `meta def` of
            // `elabSyntax` (lines 473-478) go through `elabDeclaration` (exporting the scope's).
            let constant = if !visibility.is_inferred_public(exporting, is_module) {
                mk_private_name(&self.decls.main_module, &constant)
            } else {
                constant
            };
            if let Some(g) = self.decls.generated.as_mut() {
                g.note_declarer(&constant, &label);
            }
            self.enter_const(constant, false);
        }
        for n in names {
            self.register_one(&n);
        }
        // Last: a declaration that stores a tactic is not itself a use of it, and its own name
        // was asked above (`pl_gen_autofield`).
        let stored = if self.decls.generated.is_some() {
            self.stored_tactic_of(stx)
        } else {
            StoredTactic::None
        };
        if let Some(g) = self.decls.generated.as_mut() {
            g.note_stored_tactic(stored);
        }
    }

    /// **The constants a command's elaborator declared** (step S4v, eighth run, findings R2b-F1,
    /// F3 and F4 of its second check): the text of `syntax "foo" : term` or `declare_syntax_cat c`
    /// does not name `termFoo`, `c.quot` or `Lean.Parser.Category.c`; the driver hands over what
    /// the command's handler computed, in mode N only (the predicate set). Each enters as a
    /// definition (`elabSyntax` and `elabDeclareSyntaxCat` elaborate a `def`,
    /// `Lean/Elab/Syntax.lean:294-323, 340-478`), with the namespaces of its name. A constant the
    /// text named has entered already and stays as it is. Real Lean: `pl_gen_catns`,
    /// `pl_gen_catnsimp`, `pl_gen_genconst`, `pl_gen_genreserved`.
    ///
    /// The answer: whether one entered that the text did not name. Since step S4w, part 3b,
    /// the constants of a leaf enter before the tracker elaborates the next leaf of the same
    /// command (`ContextTracker::enter_made`), so a later part sees them; the answer sets the
    /// flag of the driver's landed guard (`ContextTracker::handler_constant_entered`, part 3c).
    pub(crate) fn enter_handler_constants(&mut self, constants: &[Name], command: &Name) -> bool {
        if self.decls.generated.is_none() {
            return false;
        }
        let mut entered = false;
        let label = command.to_string();
        for constant in constants {
            if self.decls.is_own(constant) {
                continue;
            }
            // As for a declaration: Lean may have generated this name (no kind then).
            let kind_known = !self.decls.generated_constant_in_doubt(constant);
            if let Some(g) = self.decls.generated.as_mut() {
                if kind_known {
                    g.note_kind(constant, crate::env::generated::DeclKind::Definition);
                }
                g.note_declarer(constant, &label);
            }
            entered = true;
            self.enter_const(constant.clone(), false);
            let user = crate::command::names::private_to_user_name(constant);
            let mut names = Vec::new();
            decls::name_prefixes(&user, &mut |n| names.push(n.clone()));
            for n in names {
                self.register_one(&n);
            }
        }
        entered
    }
}

/// The kinds the recorders of `let rec` names look for: `letRecDecl`, `declaration`,
/// `binderTactic` (the tactic of an `autoParam`, `Lean/Parser/Term/Basic.lean:184`).
fn let_rec_kinds() -> &'static [Name; 3] {
    static KINDS: OnceLock<[Name; 3]> = OnceLock::new();
    KINDS.get_or_init(|| {
        [
            Name::dotted("Lean.Parser.Term.letRecDecl"),
            Name::dotted("Lean.Parser.Command.declaration"),
            Name::dotted("Lean.Parser.Term.binderTactic"),
        ]
    })
}

/// The functions the `let rec` and `where` declarations of `stx` add below the definition `parent`:
/// `parent ++ id`, one inside another below that one (`mkLetRecDeclView`,
/// `Lean/Elab/LetRec.lean:48-53`).
fn let_rec_functions(stx: &Syntax, parent: &Name) -> Vec<Name> {
    let [let_rec, ..] = let_rec_kinds();
    let mut out = Vec::new();
    let mut stack = vec![(stx, parent.clone())];
    while let Some((t, mut below)) = stack.pop() {
        if t.is_of_kind(let_rec) {
            // As in `ContextTracker::note_written_aux_names`.
            let id = t.get_arg(2).get_arg(0).get_arg(0).get_arg(0);
            if id.is_ident() {
                below = below.append(&id.get_id().erase_macro_scopes());
                out.push(below.clone());
            }
        }
        stack.extend(t.get_args().iter().map(|a| (a, below.clone())));
    }
    out
}

/// Whether the text of the declaration `stx` can name the declared `constant`: an identifier but
/// the declared one (`declId`) has its last component. Wider than a recursion. Not where a longer
/// constant stands (`held`): `f.induct` is that one then, not a field of `f`
/// (`env::context::may_name_local`; `p11_companion_control_other`).
fn may_name_itself(stx: &Syntax, constant: &Name, held: &dyn Fn(&Name) -> bool) -> bool {
    let user = crate::command::names::private_to_user_name(constant).erase_macro_scopes();
    let NameView::Str(_, last) = user.view() else {
        return true;
    };
    let decl_id = Name::dotted("Lean.Parser.Command.declId");
    let mut stack = vec![stx];
    while let Some(t) = stack.pop() {
        if t.is_ident() {
            let id = t.get_id().erase_macro_scopes();
            let (mut n, mut field) = (&id, None);
            while let NameView::Str(prefix, s) = n.view() {
                let longer = || {
                    field.is_some_and(|c| n.is_suffix_of(&user) && held(&Name::mk_str(constant, c)))
                };
                if s == last && !longer() {
                    return true;
                }
                field = Some(s);
                n = prefix;
            }
        } else if !t.is_of_kind(&decl_id) {
            stack.extend(t.get_args());
        }
    }
    false
}

/// Finding B-F9 (step S4v): the syntax kind that names a command in a hit of
/// [`crate::env::generated`]: the kind of the declaration inside `declaration` (`structure`,
/// `def`, …), else the command's own kind.
fn command_label(stx: &Syntax) -> String {
    let kind = stx.get_kind();
    if kind == Name::dotted("Lean.Parser.Command.declaration") {
        if let Syntax::Node(inner) = stx.get_arg(1) {
            return inner.kind.to_string();
        }
    }
    kind.to_string()
}

/// Step S4t: the command has a `deriving` clause or is the `deriving instance` command (a node
/// of kind `Lean.Parser.Command.deriving` or `Lean.Parser.Command.derivingClass`).
fn has_deriving_node(stx: &Syntax) -> bool {
    static KINDS: OnceLock<[Name; 2]> = OnceLock::new();
    let kinds = KINDS.get_or_init(|| {
        [
            Name::dotted("Lean.Parser.Command.deriving"),
            Name::dotted("Lean.Parser.Command.derivingClass"),
        ]
    });
    let mut stack = vec![stx];
    while let Some(t) = stack.pop() {
        let kind = t.get_kind();
        if kinds.contains(&kind) {
            return true;
        }
        stack.extend(t.get_args().iter());
    }
    false
}

/// Step S4v (rule (f) of [`crate::env::generated`], findings A-F2, A-F5): the attributes of the
/// pinned toolchain whose `add` declares a constant below, or beside, the constant it is applied
/// to: `ext` (`Lean/Elab/Tactic/Ext.lean:121-166`, attribute `:181`: `S.ext`, `S.ext_iff` for
/// a structure, `thm_iff` for a theorem), `gen_constructor_elims`
/// (`Lean/Meta/Constructions/CtorElim.lean:67-78`, attribute `:237`: `T.ctorElimType`,
/// `T.ctorElim`, `C.elim`), `method_specs` (`Lean/Meta/MethodSpecs.lean:117,130-131`:
/// `inst.<field>_spec`, also reserved names). The other declaring attributes make names with a
/// `_` component (`server_rpc_method`, `Lean/Server/Rpc/RequestHandling.lean:122`:
/// `_rpc_wrapped`; `computed_field`'s `_impl` / `_override`, `Lean/Elab/ComputedFields.lean:109,
/// 141`), rule (c), or fresh names with macro scopes (`simproc`, the `grind` propagators,
/// `mkFreshUserName`, `Lean/Meta/Tactic/Simp/Simproc.lean:390`,
/// `Lean/Meta/Tactic/Grind/PropagatorAttr.lean:50`), which cannot be written; `simp` and the
/// other attributes that realize equation lemmas make reserved names, rule (e).
///
/// Third run of step S4v (found by the search of every literal appended to a name, see
/// [`crate::env::generated::definition_component_generated`]): the documentation attributes
/// declare a wrapper below the constant they are applied to: `doc_role`, `doc_code_block`,
/// `doc_directive`, `doc_command` (`c.getArgs`, `Lean/Elab/DocString.lean:682`, attributes
/// `:977,1025,1128,1179`) and `doc_inline_md`, `doc_block_md` (`c.mdRenderer`, `:1250`,
/// attributes `:1258,1278`), with their `builtin_` forms (`:1004,1053,1157,1205,1268,1288`).
/// The parser attribute hooks compile `c.formatter` and `c.parenthesizer`
/// (`Lean/ParserCompiler.lean:93`): for a constant of the current file under any parser
/// attribute (on the definition's list), and for an IMPORTED constant only when forced, which
/// `run_parser_attribute_hooks` and `run_builtin_parser_attribute_hooks` do (`:100`,
/// `:160-161`).
const DECLARING_ATTRIBUTES: [&str; 17] = [
    "ext",
    "gen_constructor_elims",
    "method_specs",
    "doc_role",
    "doc_code_block",
    "doc_directive",
    "doc_command",
    "doc_inline_md",
    "doc_block_md",
    "builtin_doc_role",
    "builtin_doc_code_block",
    "builtin_doc_directive",
    "builtin_doc_command",
    "builtin_doc_inline_md",
    "builtin_doc_block_md",
    "run_parser_attribute_hooks",
    "run_builtin_parser_attribute_hooks",
];

/// The name of an attribute instance (`attrInstance`: `attrKind attr`): the identifier of
/// `Attr.simple`, else the first atom of the attribute's own syntax (`ext` has its own,
/// `Lean.Parser.Attr.ext`); `None` for an erasure (`-a` declares nothing).
fn attribute_instance_name(inst: &Syntax) -> Option<String> {
    if !inst.is_of_kind(&Name::dotted("Lean.Parser.Term.attrInstance")) {
        return None;
    }
    let attr = inst.get_arg(1);
    if attr.is_of_kind(&Name::dotted("Lean.Parser.Attr.simple")) {
        return attr
            .get_arg(0)
            .get_id()
            .erase_macro_scopes()
            .last_str()
            .map(str::to_string);
    }
    let mut stack = vec![attr];
    while let Some(t) = stack.pop() {
        if t.is_atom() {
            return Some(t.get_atom_val().trim().to_string());
        }
        if t.is_ident() {
            return t
                .get_id()
                .erase_macro_scopes()
                .last_str()
                .map(str::to_string);
        }
        stack.extend(t.get_args().iter().rev());
    }
    None
}

/// Every identifier below `stx`.
fn idents_below(stx: &Syntax, out: &mut Vec<Name>) {
    if stx.is_ident() {
        out.push(stx.get_id().erase_macro_scopes());
        return;
    }
    for a in stx.get_args() {
        idents_below(a, out);
    }
}
