//! The structure record of a `structure` / `class` command (wave W11, step S4v, third run,
//! item 2): what Lean's structure extension holds for the declared structure, computed from
//! the command's text and the records of its parents by the port of Lean's parent handling
//! ([`crate::env::structure_parents`]).
//!
//! **The parents.** Lean elaborates each parent type (`Term.elabType`,
//! `Lean/Elab/Structure.lean:875`), takes `whnf` (`:877`) and reads the structure at its head
//! (`getStructureName`, `:883-884`). The port reads the head identifier of the written type
//! and resolves it as a global name in the scope of the command
//! ([`crate::env::names::resolve_global_name`], the port of `resolveGlobalName`). It follows a
//! parent only where no local declaration can match (`locals.rs`; the structure itself is
//! skipped as Lean skips it) and that is exactly one constant without a field access, no
//! candidate the resolution passed over may have been generated (asked on a fresh record of
//! [`crate::env::generated`]: no hit reaches the driver), the hit is certain to be Lean's
//! (below), and the constant is a structure with a record: of the file, of an imported
//! module's summary, or of the shipped table when a toolchain module declares it. Every other
//! parent (an abbreviation that unfolds to a structure, a possible local variable, an
//! overloaded name, a form the port does not read) gives no record: every name below the
//! structure stays in doubt, as before.
//!
//! **A parent whose head is no identifier** (`P → Q`, `.P`, a notation, a `let` or
//! `open … in` term; `P a`, `(P a)`, `@P a` and `P.{u} a` have the head `P`) is such a form. Its structure can come from a local declaration,
//! from another scope or from a macro, and the port concludes nothing about it: no record for
//! the whole structure (`written_structure` answers no head, eighth run's review), so no name is
//! resolved in a context that may not be Lean's.
//!
//! **When the first hit is Lean's (sixth run of step S4v; finding F2 of the check of the
//! fifth run).** The port's resolution returns at its first hit, and the port's set is not a
//! lower bound of Lean's environment: it holds constants Lean refused (a declaration whose
//! name is an inherited field, a type with a member Lean refuses, any declaration whose header
//! fails to elaborate, which no text shows). Behind such a constant Lean's resolution goes on
//! to a later stage and takes another parent (real Lean, `pl_gen_parentref`: inside
//! `namespace M` the refused `M.P` hides the root `P`; `pl_gen_parentrefopen`: an explicit
//! open). So a record is made only in two cases:
//! - the hit is **certain**: a constant a module of the TOOLCHAIN declares (shipped data,
//!   written from Lean's own environment; [`crate::env::FileDecls::is_certain`]) that the
//!   TEXT names (`p ++ head` for a prefix `p` of the current namespace, or `head`), every
//!   earlier candidate was passed over with the doubt asked, and no name that only LEAN's
//!   open declarations and aliases ask (not the port's own) is held or in doubt, and no
//!   asked name is a doubtful constant the port holds (one it passed over because its text
//!   says `protected`: real Lean, `pl_gen_sumprot`, where one module declares `XP.Char`
//!   `protected` and is refused, another declares it without and is accepted). A hit the text
//!   names is not a `protected` one behind an atomic identifier either: only an explicit open
//!   declaration reaches that (eight structures of the shipped table are protected). The guard
//!   is reachable (eighth run; the seventh run said no input shows it): inside `namespace
//!   Lean.Meta` with `open Lean.Meta (Iterator)` the parent `Iterator` is the protected
//!   `Lean.Meta.Iterator` (`pl_gen_guardprot`), and Lean takes it only through the open
//!   declaration. The hit is then judged like a doubtful one. The flag read is the toolchain's
//!   own for every certain constant: the
//!   import index lists the toolchain's modules before the summaries (`frontend::layered`), and
//!   where the file's own set holds the name (a refused `syntax (name := Std.Rxc.Iterator)`,
//!   entered without the flag) the shipped table answers no record
//!   ([`crate::env::FileDecls::toolchain_structure`]), so the wrong hit ends in the wide rule. The two
//!   clauses on tables were found missing in the review of the seventh run's first instance:
//!   a certain constant can be reached through an entry of the port's table that Lean does
//!   not have (behind a refused `structure Meta.Simp`, `open Simp (Config)` gives the port
//!   `Lean.Meta.Simp.Config` and Lean `Simp.Config`: `pl_gen_tblnscert`; `export Simp
//!   (Config)` gives the port an alias that hides the root `Config` Lean takes:
//!   `pl_gen_tblalias`). A certain constant reached through a table is judged as a doubtful
//!   one, below;
//! - the hit is **doubtful**, a constant the port entered from text (of the file, or of the
//!   summary of a module outside the toolchain: seventh run, finding B1-F1 of the check of
//!   the sixth run; the sixth run took every imported constant as certain "because the
//!   import succeeded", which `#guard_msgs` makes untrue, real Lean: `pl_gen_sumparent`), and
//!   no other name that Lean's resolution can ask for the parent's identifier, at any stage
//!   and in any round of the projection loop ([`crate::env::names::resolution_asks`]), is a
//!   constant the port holds or one Lean may hold (generated or reserved:
//!   [`crate::env::FileDecls::resolution_in_doubt`], which is the wide answer where a
//!   lower-bound import records nothing). Seventh run, finding F-a2: the enumeration runs
//!   over the open declarations and aliases LEAN can have, not the port's own alone
//!   (`ContextTracker::lean_opens`, [`crate::env::FileDecls::lean_view`]; the `open` module
//!   of this directory has the argument; real Lean: `pl_gen_tblparent`).
//!
//! In every other case no record is made and the structure keeps the wide rule of step S4t
//! (every component below a structure with parents in doubt).
//!
//! **Why the second case is safe although Lean may have refused the constant `F`.**
//! Two readings. (1) Lean accepted `F`: every name Lean's resolution asks before `F` is absent
//! from Lean's environment (the port holds none and none is in doubt), so Lean stops at `F`
//! as the port does and the record is Lean's, given `F`'s own record (made at `F`'s
//! declaration under this same rule, or imported: the argument composes because a record
//! exists only where every parent, transitively, was certain; a parent without a record gives
//! none here, `elaborate_structure`). (2) Lean refused `F`: no stage of any round finds a
//! constant, so the parent's identifier is unknown or a local variable, the `extends` fails
//! and **Lean holds no structure of the declared name at all** (`Lean/Elab/Structure.lean`:
//! the header's parents are elaborated before anything is added). What the port concludes
//! from the record in reading (2):
//!
//! | conclusion from the record | reading (2): Lean holds no such structure |
//! |---|---|
//! | a name below it outside the flattened fields, the parent projections, the closed list, the conditional members and the written auxiliary names is **shown free** | right as long as the file declares the name once: nothing was generated below a structure Lean does not hold. Behind a second declaration of the same name it would not be: Lean, holding no first one, accepts it with names of its own (real Lean: `pl_gen_redecl`). Found by this argument in the sixth run and repaired there: a second declaration of a name of the file is the named gap (`refused_as_declared`, `DoubtRule::Redeclared`), so no state after it is claimed (it was not a consequence of the record alone: the lists per kind of the third run had it too) |
//! | a flattened field, a parent projection, a closed-list name is **in doubt** | wider (a named gap where Lean registers) |
//! | the **kind and the record written to the summary** | an importer reads them (a refusal under `#guard_msgs` leaves the module compilable: the sixth run's sentence "no importer exists in Lean" was untrue). In the importer the constant is doubtful again, so each conclusion of this table is drawn there under the same rule: a name below it shown free (right: Lean holds no such structure; a second declaration is the `Redeclared` gap, also against a summary's constant), a parent taken from it only when it is the only candidate (then, in this reading, Lean's `extends` fails in the importer too) |
//! | a **refusal** at a declaration site | none comes from a record: the predicate only answers doubt; refusals come from the constants entered at the declaration (the presence class of the README, a route of the landed state) |
//!
//! Planted fault `TrackerFault::CertainHitTrusted` (a toolchain constant is the parent however
//! the port reached it): caught by `pl_gen_tblnscert` and `pl_gen_tblalias`.
//!
//! Planted fault `TrackerFault::ProtectedFlagTrusted` (the `protected` flag of a text is taken
//! as Lean's): caught by `pl_gen_sumprot`.
//!
//! Planted fault `TrackerFault::ParentFirstHitTaken` (the record made from the first hit
//! whatever else resolves): caught by `pl_gen_parentref` and `pl_gen_parentrefopen`; the
//! control `pl_gen_parentown` (the file's own parent the only candidate) keeps its record.

use super::locals::{aux_local_matches, declared_local_name, header_names};
use super::possible::ListReader;
use super::{
    declared_names, full_declared_name, written_structure, ContextTracker, ParentlessStructure,
};
use crate::env::generated::AbsentSite;
use crate::env::names::{
    each_asked, resolution_asks, resolve_global_name, AskedName, Declarations, NotingDecls, Rounds,
};
use crate::env::structure_parents::{elaborate_structure, WrittenParent};
use crate::env::structures::StructureRecord;
use crate::env::FileDecls;
use crate::name::Name;
use crate::syntax::Syntax;
use std::collections::HashSet;
use std::ops::ControlFlow;

impl ContextTracker {
    /// The record of the structure the command `stx` declares, with the conditional members
    /// of its closed list; `Err(why)` when the command is no `structure` / `class` the port
    /// reads or a parent cannot be followed (the module documentation; `why` is text for the
    /// gap's message, `GeneratedDoubt::note_no_record`). `rewrites`: why the parents written in
    /// the text need not be the ones Lean elaborates (`ContextTracker::text_rewritten`).
    pub(super) fn structure_record(
        &self,
        stx: &Syntax,
        rewrites: Option<&str>,
    ) -> Result<(StructureRecord, ParentlessStructure), String> {
        let Some(doubt) = self.decls.generated.as_ref() else {
            return Err("no predicate set".to_string());
        };
        let Some(written) = written_structure(stx) else {
            return Err("the port does not read the declaration's fields or parents".to_string());
        };
        // Eighth run (finding A-M1 of its check): `Term.elabType` of a parent expands the macros
        // in force (`Lean/Elab/Structure.lean:876`; real Lean: `pl_gen_rwparent`,
        // `pl_gen_rwproj`, `pl_gen_rwpriv`, `pl_gen_rwdecl`, `pl_gen_rwsame`).
        if let Some(why) = rewrites.filter(|_| !written.parents.is_empty()) {
            return Err(format!("the parents may be rewritten: {why}"));
        }
        let curr = self.curr_namespace().clone();
        let own = declared_names(stx).first().and_then(|d| {
            let full = full_declared_name(&curr, d)?;
            Some((declared_local_name(&curr, d), full))
        });
        let mut parents = Vec::with_capacity(written.parents.len());
        for (name, head) in &written.parents {
            let Some(head) = head.as_ref() else {
                return Err("a parent is no application of an identifier".to_string());
            };
            // The local context first (`resolveLocalName`; `locals.rs`).
            match self.parent_local(stx, &curr, own.as_ref(), &parents, head) {
                ParentLocal::None => {}
                // "Structure extends itself; skipping" (`Lean/Elab/Structure.lean:878-880`).
                ParentLocal::Itself => continue,
                ParentLocal::Other(why) => return Err(why),
            }
            // The resolution on a fresh record: a candidate it passes over that Lean may
            // have generated makes the parent unknown, and nothing is recorded for the
            // driver.
            let probe_doubt = doubt.with_fresh_record();
            let probe = FileDecls {
                generated: Some(probe_doubt.clone()),
                ..self.decls.clone()
            };
            let noting = NotingDecls {
                inner: &probe,
                site: AbsentSite::ParserName,
            };
            let found = resolve_global_name(&noting, &curr, self.open_decls(), head);
            if let Some(hit) = probe_doubt.take_hits().first() {
                return Err(format!(
                    "Lean's resolution of the parent `{head}` may stop at `{}`, which {} may have made",
                    hit.name, hit.generator
                ));
            }
            let structure = match found.as_slice() {
                [(c, fields)] if fields.is_empty() => c.clone(),
                [] => {
                    return Err(format!(
                        "the parent `{head}` names no constant the port holds"
                    ))
                }
                _ => {
                    return Err(format!(
                        "the parent `{head}` is overloaded or a field access"
                    ))
                }
            };
            if let Some(other) = self.other_parent_candidate(&curr, head, &structure) {
                return Err(format!(
                    "the parent `{head}` is `{structure}` or `{other}`, whichever Lean reaches: Lean may have refused a declaration the port holds, or have generated a name the port lacks"
                ));
            }
            parents.push(WrittenParent {
                name: name.clone(),
                structure,
            });
        }
        let lookup = |c: &Name| self.known_structure(c);
        match elaborate_structure(&lookup, &parents, &written.fields) {
            Some(record) => Ok((record, written.conditional)),
            None => Err(parents
                .iter()
                .find(|p| lookup(&p.structure).is_none())
                .map(|p| format!("the parent `{}` has no structure record", p.structure))
                .unwrap_or_else(|| "the port cannot flatten the parents' fields".to_string())),
        }
    }

    /// The record of the structure `c`: the file's or a summary's, else the shipped table's.
    fn known_structure(&self, c: &Name) -> Option<StructureRecord> {
        self.decls
            .generated
            .as_ref()
            .and_then(|g| g.struct_record(c))
            .or_else(|| self.decls.toolchain_structure(c))
            .cloned()
    }

    /// The local declaration Lean's `resolveLocalName` finds for the parent identifier `head`
    /// of the structure command `stx`, whose own local is `own` (short name, full user name)
    /// and whose parents before this one are `earlier` (the documentation of `locals.rs`).
    fn parent_local(
        &self,
        stx: &Syntax,
        curr: &Name,
        own: Option<&(Name, Name)>,
        earlier: &[WrittenParent],
        head: &Name,
    ) -> ParentLocal {
        #[cfg(feature = "instrument-faults")]
        if self.fault == super::TrackerFault::ParentLocalsIgnored {
            return ParentLocal::None;
        }
        let given = head.erase_macro_scopes();
        let block = self.mutual.as_deref();
        // An ordinary local at any prefix wins outright.
        let header = header_names(stx);
        let mut p = given.clone();
        while !p.is_anonymous() {
            let whole = p == given;
            let of_header = [&header, &*self.head().variables]
                .into_iter()
                .chain(block.map(|b| &b.headers))
                .any(|names| names.may_bind(&p, whole));
            let field = |s: &str| {
                earlier.iter().any(|e| {
                    let last = || e.structure.last_str().map(|l| format!("to{l}"));
                    e.name.clone().or_else(last).as_deref() == Some(s)
                        || self
                            .known_structure(&e.structure)
                            .is_none_or(|r| r.flattened.iter().any(|f| f == s))
                })
            };
            if of_header || (p.is_atomic() && p.last_str().is_some_and(field)) {
                return ParentLocal::Other(format!(
                    "the parent `{head}` may be read through the local `{p}` (a binder, a section variable or a field of an earlier parent)"
                ));
            }
            p = p.get_prefix();
        }
        // The other elements of the block, then the structure itself.
        let sibling = block
            .into_iter()
            .flat_map(|b| b.locals.iter())
            .find(|(s, f)| {
                own.is_none_or(|(_, o)| o != f) && aux_local_matches(curr, s, f, &given)
            });
        if let Some((_, full)) = sibling {
            return ParentLocal::Other(format!(
                "the parent `{head}` is `{full}` of the same `mutual` block, which Lean refuses"
            ));
        }
        match own {
            None => ParentLocal::None,
            Some((short, full)) if aux_local_matches(curr, short, full, &given) => {
                if head.has_macro_scopes() || short.has_macro_scopes() {
                    ParentLocal::Other(format!(
                        "the parent `{head}` or the structure has macro scopes, and the port does not follow Lean's comparison"
                    ))
                } else {
                    ParentLocal::Itself
                }
            }
            Some(_) => ParentLocal::None,
        }
    }

    /// Another constant than the port's hit `structure` that Lean's resolution of the parent
    /// identifier `head` can answer, whatever subset of the doubtful constants Lean holds (the
    /// module documentation); `None`: the hit is Lean's, or Lean refuses the structure.
    pub(super) fn other_parent_candidate(
        &self,
        curr: &Name,
        head: &Name,
        structure: &Name,
    ) -> Option<Name> {
        // The planted faults of the sixth and the seventh run.
        #[cfg(feature = "instrument-faults")]
        if (self.fault == super::TrackerFault::CertainHitTrusted
            && self.decls.is_certain(structure))
            || self.fault == super::TrackerFault::ParentFirstHitTaken
            || (self.fault == super::TrackerFault::SummaryConstantsCertain
                && !self.decls.is_own(structure))
        {
            return None;
        }
        // Seventh run (findings F-a2 and B1-F1): over the open declarations and aliases Lean
        // may hold (`env::context::open`).
        let view = self.decls.lean_view(self.tables_as_lean());
        // A certain hit that the text itself names (`p ++ head` for a prefix `p` of the
        // current namespace, or `head`) is found by Lean's resolution without any table: the
        // names the port lacks and its own resolution asked before it were asked for the doubt
        // (`structure_record`'s record is empty here), and those after it Lean does not
        // reach. A name only Lean's tables ask, and every DOUBTFUL constant the port holds
        // under an asked name (its `protected` flag comes from the text too, so the port may
        // have passed over it where Lean stops), is another candidate all the same. A certain
        // hit reached THROUGH an open declaration or an alias of the port is no better than a
        // doubtful one: Lean may lack the entry and go on.
        let by_text = self.decls.is_certain(structure)
            && named_by_text(curr, head, structure)
            && !(head.is_atomic() && self.decls.is_protected(structure));
        let passed: HashSet<AskedName> = if by_text {
            resolution_asks(&self.decls, curr, self.open_decls(), head)
                .into_iter()
                .collect()
        } else {
            HashSet::new()
        };
        #[cfg(feature = "instrument-faults")]
        let flag_trusted = self.fault == super::TrackerFault::ProtectedFlagTrusted;
        #[cfg(not(feature = "instrument-faults"))]
        let flag_trusted = false;
        let settled = |a: &AskedName| {
            passed.contains(a)
                && (flag_trusted || !self.decls.contains(&a.name) || self.decls.is_certain(&a.name))
        };
        // The names are asked in Lean's order and only up to the first hit (ninth run: the
        // possible open declarations are made as they are read).
        let mut opens = self.lean_opens();
        let mut hit = None;
        each_asked(&view, curr, &mut opens, head, Rounds::All, &mut |a| {
            if a.name != *structure
                && !settled(&a)
                && (self.decls.contains(&a.name) || self.decls.resolution_in_doubt(&a.name))
            {
                hit = Some(a.name);
                return ControlFlow::Break(());
            }
            ControlFlow::Continue(())
        });
        self.possible_opens
            .note_size(ListReader::Parent, opens.made());
        hit
    }
}

/// What the local context answers for a parent's identifier (`ContextTracker::parent_local`).
enum ParentLocal {
    /// No local matches: the global resolution decides.
    None,
    /// The structure being declared: Lean skips the parent.
    Itself,
    /// Another local can match, or Lean refuses the parent; the text for the gap's message.
    Other(String),
}

/// Whether `found` is `p ++ head` for a prefix `p` of the namespace `curr` (the anonymous one
/// included, `_root_` removed): a name Lean's resolution asks without reading an open
/// declaration or an alias (`resolveQualifiedName`, `resolveExact`,
/// `Lean/ResolveName.lean:151-179`).
pub(super) fn named_by_text(curr: &Name, head: &Name, found: &Name) -> bool {
    let exact = head.replace_prefix(&Name::mk_simple("_root_"), &Name::anonymous());
    let mut p = curr.clone();
    loop {
        if p.append(head) == *found {
            return true;
        }
        if p.is_anonymous() {
            return exact == *found;
        }
        p = p.get_prefix();
    }
}
