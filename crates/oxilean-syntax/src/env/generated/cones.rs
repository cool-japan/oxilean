//! **The names below which everything is in doubt, and stays so** (step S4w): which names the
//! description of the possible open declarations keeps as roots and steps instead of one by
//! one ([`super::absorbed`], `env::context::possible`).
//!
//! **What is claimed.** Let [`GeneratedDoubt::cone`] answer [`Cone::Lasting`] for a name `S`.
//! Then for every identifier `id` without macro scopes
//!
//! 1. `S ++ id` is in doubt as a namespace (`FileDecls::namespace_in_doubt`),
//! 2. every name strictly below `S` is in doubt as a constant (`FileDecls::resolution_in_doubt`),
//! 3. `S ++ id` has a lasting cone too, and
//! 4. all of it stays true to the end of the file.
//!
//! **The proof, rule by rule.** Write `u(n)` for the user name of `n`
//! (`private_to_user_name`). When `S` is private, or does not start with `_private`, or is the
//! anonymous name and `id` is not private, then `u(S ++ id) = u(S) ++ id`: every component of
//! `u(S)` and every name above `u(S)` is one of `u(S ++ id)`. The exception is a name `S` that
//! ends INSIDE a private prefix (`_private.M`): an identifier with a number (`0.W`) completes
//! it, and the user name is `W`. Such an `S` has a lasting cone only by a rule that reads the
//! name itself, or by one that holds for every name.
//!
//! | rule | what it reads | why 1 to 3 | why 4 |
//! |---|---|---|---|
//! | a set name (a rewritten definition, a `with_decl_name%` name) | a name at or above `u(S)` in `rewritten`, `imported_rewritten` | the name stands above `u(S ++ id)` too; the anonymous one stands above every name | `rewritten` only grows |
//! | a `let rec` of any name, or an import that records none | nothing of the name | it holds for every name but the anonymous one | the sets only grow, `stored` only rises |
//! | (c): a component `_…` other than `_root_` | the components of `u(S)` | the component is one of `u(S ++ id)` | the name alone decides |
//! | (b): a component `inst…` in a namespace that ran an instance-name generator | the components of `u(S)` | the same | `inst_namespaces` only grows |
//! | a `let rec` of a `variable` command | the names at or above `u(S)` | the names at or above `u(S)` stand above `u(S ++ id)`. The clause for a NAMESPACE (`Nq` of `let rec Nq.go`) gives no cone and is not asked | `variable_let_recs` only grows |
//! | R1: a first component of the shape of a root auxiliary | the first component of `u(S)` | the first component of `u(S ++ id)` is the same (not for the anonymous `S`, not inside a private prefix) | the name alone decides |
//! | (a) and (f): a constant `p`, declared outside the toolchain or touched, and the component `s` right below it, `p ++ s` at or above `S` or `u(S)` | the pair | the loop of `possibly_generated_core` meets the pair for every name at or below `p ++ s`, asked as [`GeneratedDoubt::lasting_pair`] asks it (below) | below |
//!
//! **Rule (a), the pair `(p, s)`.** It is asked as for a namespace, the narrower question: for
//! a name strictly below `p ++ s` the core asks it as a namespace or, while `p ++ s` is not
//! held, as a name, and what the second reading adds (the extending clause, a closed list that
//! holds the written names too) only widens. What the pair reads can change like this
//! afterwards:
//!
//! - *is `p` declared or touched*: both sets only grow, the view of the imports is fixed;
//! - *is `p ++ s` certain* (a toolchain constant that no text declares): the imports are fixed,
//!   and a declaration of the file ends the certainty, never begins it;
//! - *a component with an uppercase first letter, or a number*: the written auxiliary names
//!   and the rewritten definitions, which only grow;
//! - *a lowercase component on the pass over the touched constants*: no list is asked;
//! - *a lowercase component on the pass over the declared constants* is answered by the closed
//!   list of the constant's kind. `ContextTracker::enter_const` is the one place where a
//!   constant enters. The kind and the record of `p` are noted in the command that declares
//!   `p`; when it enters again they are forgotten for good, and then no list answers: every
//!   lowercase component is in doubt. So a list is never replaced by a narrower one, WITH ONE
//!   EXCEPTION: the sets of the structures without parents are kept by user name and noted
//!   before a refused declaration is skipped. An imported structure `p` that is in none of
//!   them, or whose conditional members (`ext`, `ext_iff`, `ofNat`, `ofNat_ctorIdx`) its
//!   module recorded, is answered by the FILE's list as soon as the file notes a structure
//!   without parents of the same user name (a private one beside it, or a declaration Lean
//!   refuses). For a structure that this can happen to the pair is lasting only when that
//!   list holds the component as well.
//!
//! What is in doubt now and not shown to last ([`Cone::Unsettled`], the pairs of that
//! exception) is kept one by one, as the list did. These entries double with every identifier
//! opened later; `PossibleOpensReport::unsettled` counts them.
//!
//! **A name inside a private prefix** ([`Cone::UntilNumber`]; `open _private` can be written) is
//! in doubt by rule (c), its component `_private`, and so is `S ++ id` for every `id` WITHOUT a
//! number: claims 1 to 4 hold for those. An identifier with a number may complete the prefix,
//! and then the user name decides. So such entries are described like the others up to the
//! first opened identifier with a number, which no text gives; there they are written out
//! (`AbsorbedSet::release`; `PossibleOpensReport::largest_numbered` counts them) and each is
//! asked.

use super::absorbed::{inside_private_prefix, TouchedPattern};
use super::{parentless_component_generated, DeclKind, GeneratedDoubt, Pass, StoredTactic};
use crate::command::names::private_to_user_name;
use crate::name::{Name, NameView};

/// What the rules say about the names below a name (the [module documentation](self)).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cone {
    /// Nothing for all of them.
    None,
    /// All of them are in doubt now; it is not shown that they stay so.
    Unsettled,
    /// All of them that an identifier without a number gives are in doubt to the end of the
    /// file: the name ends inside a private prefix, which a number completes.
    UntilNumber,
    /// All of them are in doubt to the end of the file.
    Lasting,
}

/// The last component of `n` when it is a string.
fn last(n: &Name) -> Option<&str> {
    match n.view() {
        NameView::Str(_, s) => Some(s),
        _ => None,
    }
}

impl GeneratedDoubt {
    /// Whether `name` is at or below a set name (`below_set_name`), or inside a private prefix
    /// while the anonymous name is one.
    pub(crate) fn is_below_set_name(&self, name: &Name) -> bool {
        if name.has_macro_scopes() {
            return false;
        }
        let user = if inside_private_prefix(name) {
            Name::anonymous()
        } else {
            private_to_user_name(name)
        };
        self.set_name_above(&user, true).is_some()
    }

    /// What the rules say about the names below `name` (the [module documentation](self)).
    /// `declared`: declared by the file or a module read from its text; `is_constant`: held.
    pub(crate) fn cone(
        &self,
        name: &Name,
        declared: &dyn Fn(&Name) -> bool,
        is_constant: &dyn Fn(&Name) -> bool,
    ) -> Cone {
        if name.has_macro_scopes() {
            return Cone::None;
        }
        if self.is_below_set_name(name) || self.every_name_in_doubt() {
            return Cone::Lasting;
        }
        if name.is_anonymous() {
            return Cone::None;
        }
        let user = private_to_user_name(name);
        let mut found = self.pair_above(name, declared, is_constant);
        if found != Cone::Lasting && user != *name {
            found = match self.pair_above(&user, declared, is_constant) {
                Cone::None => found,
                other => other,
            };
        }
        if found == Cone::Lasting || !self.user_name_in_doubt(&user) {
            found
        } else if inside_private_prefix(name) {
            Cone::UntilNumber
        } else {
            Cone::Lasting
        }
    }

    /// Hands over the names, besides the constants the file holds, that the rules compare a
    /// name with: a name that is at or above none of them, nor above a constant, is in doubt
    /// only by its own components (step S4w, `env::context::targets`).
    pub(crate) fn each_rule_name(&self, visit: &mut dyn FnMut(&Name)) {
        self.inst_namespaces.keys().for_each(&mut *visit);
        self.rewritten.keys().for_each(&mut *visit);
        self.touched.keys().for_each(&mut *visit);
        self.variable_let_recs.iter().for_each(&mut *visit);
        for set in [
            &self.imported_inst,
            &self.imported_rewritten,
            &self.imported_touched,
            &self.imported_variable_let_recs,
        ] {
            set.iter().flat_map(|s| s.iter()).for_each(&mut *visit);
        }
        // The other names of a pattern: `begins_a_touched_name`.
        for p in self.touched_pattern_list() {
            p.set.roots().iter().for_each(|r| visit(&r.name));
            if let Some(t) = &p.targets {
                t.names().iter().for_each(&mut *visit);
            }
        }
    }

    fn touched_pattern_list(&self) -> impl Iterator<Item = &TouchedPattern> {
        let own = self.touched_patterns.patterns();
        own.chain(self.imported_touched_patterns.patterns())
    }

    /// Whether a touched name that a pattern stands for can begin with `n` (never a wrong no),
    /// for an `n` without a cone ([`Self::cone`]) that no root of a pattern begins with
    /// ([`Self::each_rule_name`]).
    ///
    /// Below a root of a pattern of the FILE everything is in doubt, so such an `n` lies below none;
    /// but what puts a private root in doubt need not do so under its user name. What put a root of
    /// ANOTHER module's pattern in doubt may be hidden here altogether (a private import): those are
    /// asked for all their names.
    pub(crate) fn begins_a_touched_name(&self, n: &Name) -> bool {
        self.touched_patterns
            .patterns()
            .any(|p| p.begins_by_user_name(n))
            || self
                .imported_touched_patterns
                .patterns()
                .any(|p| p.begins(n))
    }

    /// The `let rec` names that put every name in doubt that ENDS with one of them above it: a
    /// stored tactic can be elaborated below any name (`below_variable_let_rec`).
    pub(crate) fn let_recs_below_any_name(&self) -> Vec<Name> {
        if self.stored_tactic() == StoredTactic::None {
            return Vec::new();
        }
        let imported = self.imported_variable_let_recs.iter();
        self.variable_let_recs
            .iter()
            .chain(imported.flat_map(|s| s.iter()))
            .filter(|r| !r.is_anonymous())
            .cloned()
            .collect()
    }

    /// `below_variable_let_rec` answers for every name.
    fn every_name_in_doubt(&self) -> bool {
        (self.imported_variable_let_recs.is_none() && self.any_lower_bound_import())
            || (self.stored_tactic() != StoredTactic::None && self.let_rec_of_any_name())
    }

    /// Rules (b) and (c) and the names of `variable` commands, for a user name.
    fn user_name_in_doubt(&self, user: &Name) -> bool {
        let mut n = user.clone();
        while !n.is_anonymous() {
            let above = n.get_prefix();
            if let Some(s) = last(&n) {
                if s.starts_with('_') && s != "_root_" {
                    return true;
                }
                if s.starts_with("inst")
                    && (self.inst_namespaces.contains_key(&above)
                        || (self.any_lower_bound_import()
                            && self
                                .imported_inst
                                .as_ref()
                                .is_none_or(|set| set.contains(&above))))
                {
                    return true;
                }
            }
            n = above;
        }
        self.below_variable_let_rec(user, false).is_some()
    }

    /// Rules (a) and (f) for the pairs at or above `form`.
    fn pair_above(
        &self,
        form: &Name,
        declared: &dyn Fn(&Name) -> bool,
        is_constant: &dyn Fn(&Name) -> bool,
    ) -> Cone {
        let pass = |declared: bool| Pass {
            declared,
            namespace: true,
        };
        let mut found = Cone::None;
        let mut below = form.clone();
        let mut p = form.get_prefix();
        while !p.is_anonymous() {
            let s = last(&below);
            let by_declared = declared(&p) && self.component_possibly_generated(&p, s, pass(true));
            let lasting = by_declared && self.lasting_pair(&p, s);
            let by_touched = !lasting
                && self.touched_by(&p, is_constant).is_some()
                && self.component_possibly_generated(&p, s, pass(false));
            // `p ++ s` certain: no generator's (`possibly_generated_core`).
            if (by_declared || by_touched) && (!is_constant(&below) || declared(&below)) {
                if lasting || by_touched {
                    return Cone::Lasting;
                }
                found = Cone::Unsettled;
            }
            below = p.clone();
            p = p.get_prefix();
        }
        found
    }

    /// Whether rule (a) or (f) holds every NAME below `form` in doubt now, by a pair at or above
    /// it. [`Self::cone`] asks the pairs for namespaces; below a structure with parents, or one of
    /// which that is not known, every component can be an inherited field, which is no namespace,
    /// so there a name is in doubt where the cone is [`Cone::None`]. For a name strictly below
    /// `form` a pair is evaluated as here, whatever the name (`possibly_generated_core`).
    ///
    /// **This does not last** (the final check of step S4w, part A, F3). What the pair `(p, s)` reads
    /// only grows, as the [module documentation](self) shows, but for one thing: once `p ++ s` is
    /// held or declared (`ContextTracker::enter_const` on a later `def U.W`, `U` a structure with
    /// parents) the names below it are asked as for a namespace, the extending clause and the record
    /// of the parents no longer answer, and `U.W.N.x` is free. So a set of targets keeps the names
    /// for which it was asked (`TargetSet::rests_on`), and a reader that takes an earlier set for
    /// names in doubt asks again (`env::context::targets`, `still_in_doubt`).
    pub(crate) fn every_name_below_in_doubt(
        &self,
        name: &Name,
        declared: &dyn Fn(&Name) -> bool,
        is_constant: &dyn Fn(&Name) -> bool,
    ) -> bool {
        let below_form = |form: &Name| {
            let mut below = form.clone();
            let mut p = form.get_prefix();
            while !p.is_anonymous() {
                let (held, written) = (is_constant(&below), declared(&below));
                let s = last(&below);
                let pass = |declared: bool| Pass {
                    declared,
                    namespace: held || written,
                };
                if (!held || written)
                    && ((declared(&p) && self.component_possibly_generated(&p, s, pass(true)))
                        || (self.touched_by(&p, is_constant).is_some()
                            && self.component_possibly_generated(&p, s, pass(false))))
                {
                    return true;
                }
                below = p.clone();
                p = p.get_prefix();
            }
            false
        };
        if name.has_macro_scopes() {
            return false;
        }
        let user = private_to_user_name(name);
        below_form(name) || (user != *name && below_form(&user))
    }

    /// Whether the doubt about the component `s` right below the declared constant `p`, which
    /// holds now, holds to the end of the file (the [module documentation](self)).
    fn lasting_pair(&self, p: &Name, s: Option<&str>) -> bool {
        #[cfg(feature = "instrument-faults")]
        if self.fault_every_pair_lasts {
            return true;
        }
        let Some(s) = s else {
            return true;
        };
        let user = private_to_user_name(p);
        if s.chars().next().is_some_and(char::is_uppercase)
            || self.rewritten_holds(&user)
            || self.kind_of(p) != Some(DeclKind::Structure)
            || self.struct_record(p).is_some_and(|r| !r.parents.is_empty())
            || self.extending.contains(&user)
            || self
                .imported_extending
                .as_ref()
                .is_some_and(|set| set.contains(&user))
        {
            return true;
        }
        parentless_component_generated(s)
            || self.written_aux_holds(s)
            || self.parentless_extra.contains(&Name::mk_str(&user, s))
    }
}
