//! **The declaration set as a lower bound** (wave W11, step S4t; group R3 of the reviews):
//! no conclusion from a name or a namespace that Lean may have generated.
//!
//! The declaration set and the namespace set the port holds for a file ([`super::FileDecls`],
//! [`super::NamespaceSet`]), and those a module summary gives its importers, are a **lower
//! bound** of Lean's environment: Lean adds names the port does not enter. In mode G the
//! environment is Lean's recorded one and nothing here applies: [`super::FileDecls::generated`]
//! is `None` there (only the mode-N header of [`crate::frontend`] sets it), so every function
//! below answers as before (no hit is recorded, no answer changes).
//!
//! # 1. The inventory: generators of declaration names and namespaces (Lean v4.37.0-rc1)
//!
//! Paths below `src/lean/Lean/` of the pinned toolchain. For each generator: what the port does
//! (**E** enters the name and its namespace prefixes exactly as Lean; **N** enters nothing;
//! **T** the name is not computable from the text alone).
//!
//! | generator | names (shape) | port |
//! |---|---|---|
//! | `instance` without a name: `mkInstanceName` (`Elab/DeclNameGen.lean:270-278`) → `NameGen.mkBaseNameWithSuffix' "inst"` (`:246-254`) → `mkBaseNameWithSuffix` (`:219-235`: `"inst" ++` a name made from the elaborated type, the project's `moduleToSuffix` (`:205-208`) when no constant of the type is of the project, fresh macro scopes when one has them) → `mkUnusedBaseName` (`Elab/Util.lean:230-241`: `_1`, `_2`, … against `Macro.hasDecl`) | `curr ++ inst…` | T (elaborated type) |
//! | deriving handlers: `mkInstName` (`Elab/Deriving/Util.lean:103-109`, same generator), the instance command `instance $(mkIdent instName)` (`:170`) in the current namespace; auxiliary functions `instName ++ fnPrefix` (`:116-122`; e.g. `instReprS.repr`, `Elab/Deriving/Repr.lean:93-105`), which register the namespace `instName` | `curr ++ inst…`, `curr ++ inst… ++ f` | T |
//! | the delta deriving of a `def` (`Elab/Deriving/Basic.lean:178-218`): `mkInstanceNameOfType` (`Elab/DeclNameGen.lean:291-304`, `findUnusedName` in the current namespace, private when the type names a private constant) | `curr ++ inst…` | T |
//! | `DecidableEq` on an enumeration (`Elab/Deriving/DecEq.lean:221-269`): `T.ofNat`, `T.ofNat_ctorIdx` | under `T` | N |
//! | `inductive`, `structure`, `class`, `mutual` (`Elab/MutualInductive.lean:1546-1581` `mkAuxConstructions`: `casesOn`, `recOn`, `ctorIdx`, `noConfusion(Type)`, `below`, `brecOn`, the `SizeOf` instances and lemmas, `IndPredBelow`; the kernel's `rec`; injectivity lemmas `C.inj`, `C.injEq`; structure projections, parent projections, `_default` / `_inherited_default` functions (`Elab/Structure.lean:1343-1391`), `ext` / `ext_iff`) | under `T` (constructors and fields: entered, [`super::context`]'s `members`) | E for the type, its constructors and fields; N for the rest |
//! | definitions, theorems, instances: matchers `f.match_<n>` (`Meta/Match/Match.lean:1119`), abstracted proofs `f.proof_<n>` (`Meta/Tactic/AuxLemma.lean:49`, `mkAuxDeclName` `CoreM.lean:149-153` with the prefix `withDeclNameForAuxNaming f` `Elab/PreDefinition/Basic.lean:125`), `where` / `let rec` auxiliaries `f.go` (`Elab/LetRec.lean:50`), equation and unfold lemmas `f.eq_<n>`, `f.eq_def` (reserved names realized on demand: [`super::decls::is_reserved_name_candidate`]), functional induction `f.induct`, `f.fun_cases`, `f.mutual_induct` (`Meta/Tactic/FunIndInfo.lean:50-64`), `_unsafe_rec`, `_unary`, `_mutual` of `partial` / well-founded definitions, `opaque` implementations | under `f` | N (the `where` / `let rec` names are recorded, not entered: rule (a)'s narrowing) |
//! | `mkAuxDeclName` without a declaration (`CoreM.lean:102-124`: `<prefix>.<infix>_<n>`, `_aux`, `_proof`, `_auxLemma`, `_example`, …) and the macro-rule and elaborator auxiliaries of `macro`, `elab`, `notation`, the mixfix commands, `syntax … macro_rules` (`_aux_<module>___macroRules_…`) | a component that starts with `_` | N (the `syntax` / `notation` kinds and parser constants themselves: E, [`crate::command::names::syntax_generated_name`]) |
//! | `@[ext]` on a theorem (`Elab/Tactic/Ext.lean:137-143`): `extName ++ "_iff"` beside it | sibling `c_iff` of a constant `c` | N |
//! | private names: `_private.<module>.0 ++ n` of a generated name | the shapes above behind the private prefix | as above |
//! | `initialize` (`initFn` with macro scopes), the hygienic names of every quotation (`_@`, `_hyg`) | names with macro scopes | not writable in the text; the port's own hygienic names are counted by [`crate::frontend`]'s hygiene |
//! | `export` aliases, Batteries' `alias`, `register_option`, `declare_syntax_cat`, `syntax`, `notation`, parser definitions | written names | E |
//!
//! Generators of user code (Mathlib's `@[simps]`, `@[to_additive]`, `initialize_simps_projections`,
//! …) are outside this table: rule E (the crate-private `frontend::usercode`) already makes them a gap (or
//! the caller's opt-in Assumed, whose assumption covers what that code declares).
//!
//! # 2. The sites: where the port concludes from absence
//!
//! Every conclusion goes through one of two questions, found by their uses (not by this list):
//! **`env.contains`** of the declaration set ([`super::names::Declarations::contains`] /
//! `contains_decl` of [`super::FileDecls`]) and **`isNamespace`** of the namespace set
//! ([`super::NamespaceSet::contains`], asked through [`super::StateEnv`]'s `is_namespace` while
//! the engine parses and through the tracker's `resolve_ns_core` while it elaborates).
//!
//! | site | conclusion | Lean when the name exists |
//! |---|---|---|
//! | `command::syntax_cmd::syntax_registration` (`syntax (name := …)`, `declare_syntax_cat`, the named `macro`, `elab`, `notation`, mixfix forms that expand to it) | a new name is free: the parser registers | `has already been declared`: nothing registered (finding A-F1) |
//! | `command::names::syntax_generated_name`, `mk_unused_base_name` (`has_decl`) | the generated kind name is the first free one | the next index |
//! | `command::pdef::decl_alias`, `command::pdef::elab` (parser definitions, their names and bodies) | a name is free / a body identifier resolves to one constant | refused, or resolves otherwise (finding B9) |
//! | `env::names::resolve_global_name` and every caller (`command::macro_eval` antiquotation terms, B1; `command::macro_code`, B9; attribute targets; the class and type names of instances and derivings; alias targets; `export`) | an identifier is unknown, or one candidate | resolves to the generated constant, or ambiguous |
//! | `env::context::open` (`open` in all its forms, `open … in`, `export`) and the engine's activation of `open … in` (`parser::resolve_namespace`) | `unknown namespace`: the whole command is dropped | the namespace is opened (finding A-F2) |
//! | importers: the declarations and namespaces of a module summary | as above, in the importer | as above |
//!
//! # 3. The rule
//!
//! A conclusion from absence is taken only where the name or namespace is **shown free**: Lean
//! cannot have generated it in the file so far, nor in a module of the import closure outside the
//! toolchain (the toolchain's own set is complete: it is the dump). A site that concludes from
//! absence tells the environment ([`super::names::Declarations::note_absent`]), which asks
//! [`GeneratedDoubt::possibly_generated`]; where it holds, the answer is recorded as a
//! [`DoubtHit`] and the mode-N driver makes the state
//! from this command on the named gap `ContextNotPlain` with the condition
//! `GeneratedNameInDoubt` (never passed over under the opt-in Assumed: it is Lean's elaboration
//! the port cannot show, not user code). The predicate is derived from the shapes of section 1:
//! - (a) the name lies under a constant `c` (`c ++ s ++ …`, at any depth) declared by the file or
//!   by a module of the closure outside the toolchain, and the component `s` right below `c`
//!   is one a generator can have made: every row "under `T`" / "under `f`". **The narrowing
//!   (instance 3 of the step), from the generators' source**: every suffix Lean appends below
//!   a declared name is a literal that starts with a lowercase letter or `_` (the table above;
//!   the full list of `declName ++ \`…` / `Name.str … "…"` sites of `Lean/Elab`, `Lean/Meta`,
//!   `Lean/Compiler` and `Lean/Server` was searched for a literal that starts with an uppercase
//!   letter: none generates one, and the quotations of the deriving handlers, as the
//!   `RpcEncodablePacket` of `Lean/Server/Rpc/Deriving.lean:48,101`, are hygienic), or a name
//!   the text gives that the port does not enter, propagated below a constant: a `where` /
//!   `let rec` declaration (`Lean/Elab/LetRec.lean:50`: `parentName ++ shortDeclName`), a
//!   named parent (`extends h : P`, `Lean/Parser/Command.lean:306-307`), a computed field
//!   (`Lean/Elab/MutualInductive.lean:1643`), and the fields a structure inherits: Lean refuses
//!   `S.X` for every field of `getStructureFieldsFlattened` (`checkIfShadowingStructureField`,
//!   `Lean/Elab/DeclModifiers.lean:256-264`) with no constant `S.X`. The tracker records every
//!   component of those written names ([`GeneratedDoubt::note_written_aux`]) and every
//!   structure with parents (an `extends` clause, `class abbrev`; [`GeneratedDoubt::note_extending`]);
//!   module summaries carry both (`aux_names`, `extending`, format 16; an import without the
//!   record leaves every component in doubt). So `s` is shown free when it starts with an
//!   uppercase letter, is none of the written names and `c` has no parents; and a level whose
//!   `c ++ s` is itself declared is no generator's (fixtures `pl_gen_free`, `pl_gen_parent`,
//!   `pl_gen_letrec`, `pl_gen_inherit`, answered by real Lean);
//! - (b) the name is `ns ++ inst… (++ …)` where `ns` is a namespace in which the file ran an
//!   instance-name generator (an `instance` without a name, a `deriving` clause, `deriving
//!   instance`, a delta deriving; recorded by the tracker), or in which a module of the closure
//!   outside the toolchain ran one (its summary's `instance_namespaces`, format 16; every
//!   namespace when a summary does not record them);
//! - (c) a component starts with `_` (other than `_root_` and the private prefix);
//! - (d) the last component is `s_iff` and `prefix ++ s` is a constant as in (a).
//!
//! For a namespace, also: the namespace is itself such a constant (an auxiliary under it, as a
//! matcher `f.match_1` or `instReprS.repr`, registers it). A private name is tested by its user
//! name and by itself; a name with macro scopes is not tested (it cannot be written).
//!
//! **The sites under the rule (step S4t, first part).** The two settled ones: the name checks of
//! `command::syntax_cmd` (`syntax (name := …)` and the forms that expand to it, `syntax`
//! abbreviations; finding A-F1) and every namespace test (the tracker's `resolve_ns_core` for
//! `open` in all its forms and `export`, the engine's `open … in` through
//! [`super::StateEnv`]'s `is_namespace`; finding A-F2), and the identifiers of a macro's terms
//! that resolve to nothing (the driver's resolver of a definer's antiquotation terms, finding
//! B1 of the S4b review, also used for the bodies of `@[macro k] def`: every candidate
//! `ns'' ++ id` of `resolveGlobalName` is asked). **Not yet**: an identifier that resolves to
//! ONE constant where a generated one would make Lean's answer ambiguous or different, and the
//! other callers of `env::names::resolve_global_name` (`command::macro_code` beyond the unknown
//! case, B9; parser bodies; attribute, instance, deriving and alias targets),
//! the generated kind names (`command::names::mk_unused_base_name`, `syntax_generated_name`),
//! `command::pdef::decl_alias`, `command::pdef::elab`'s name check, and importers' other uses.
//! A first version asked the predicate in every `contains` of [`super::FileDecls`]; on the
//! crate's own real-Lean fixtures it turned known states with Lean's trees into gaps in seven
//! test binaries (e.g. `impRiP.parenthesizer`, under a parser constant of the file; `_a`, a
//! user name with a leading `_`; `W11A.Check.proofReconstruction` and
//! `Mathlib.Tactic.Superscript.Mapping.superscript`, under a namespace that is a constant of
//! the file): those names are lowercase or `_` components, which the uppercase narrowing below
//! does not free; those sites need the exact suffixes Lean's generators produce for each kind
//! of constant (a kind the declaration sets would have to keep) before they can be put under
//! the rule without that cost.
//!
//! **Wider than Lean**: (a) holds for every lowercase or `_` component below a type or a
//! definition, whereas Lean generates a fixed set of suffixes there (which set depends on the
//! kind of the constant, which the declaration sets do not keep), and for every component
//! below a structure with parents (its inherited fields are not computed), and (b) holds for every
//! `inst…` name of a namespace whatever type the instance has. The cost in rows is measured by
//! the full runs (`README.md`). Entering the names Lean's rule computes from the text alone
//! (`mkInstName` for a type of the file, `T.ofNat`, the recursors and their kin) is not done:
//! the doubt stands for them (a gap, never a known state).

use crate::name::{Name, NameView};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// One conclusion from absence on a name the predicate calls possibly generated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DoubtHit {
    /// The name (or namespace) in doubt.
    pub name: Name,
    /// `true` for a namespace test.
    pub namespace: bool,
    /// The generator that may have made it (section 1).
    pub generator: String,
}

/// **The predicate "possibly generated"** and the record of its hits (see the
/// [module documentation](self)). Cloning shares the record.
#[derive(Clone, Debug, Default)]
pub struct GeneratedDoubt {
    /// Per module of the import index ([`super::ModuleDecls`] order): its declaration set is a
    /// lower bound (a module outside the toolchain).
    pub(crate) lower_bound: Arc<[bool]>,
    /// The namespaces in which the file ran an instance-name generator, with the first command.
    inst_namespaces: Arc<BTreeMap<Name, String>>,
    /// The namespaces in which the lower-bound modules of the closure ran an instance-name
    /// generator, from their summaries (`ModuleSummary::instance_namespaces`); `None` when one
    /// of them does not record it (then every namespace is in doubt).
    imported_inst: Option<Arc<std::collections::BTreeSet<Name>>>,
    /// The written auxiliary names of the file (rule (a)'s narrowing): every component of the
    /// name of a `where` / `let rec` declaration and of a named parent (`extends h : P`).
    written_aux: Arc<std::collections::BTreeSet<String>>,
    /// The same names of the lower-bound modules of the closure, from their summaries
    /// (`ModuleSummary::aux_names`); `None` when one of them does not record them (then every
    /// component below one of their constants is in doubt).
    imported_aux: Option<Arc<std::collections::BTreeSet<String>>>,
    /// The structures of the file whose fields Lean flattens from parents (an `extends`
    /// clause, `class abbrev`): an uppercase component right below one can be an inherited
    /// field (`checkIfShadowingStructureField`).
    extending: Arc<std::collections::BTreeSet<Name>>,
    /// The same structures of the lower-bound modules of the closure, from their summaries
    /// (`ModuleSummary::extending`); `None` when one of them does not record them.
    imported_extending: Option<Arc<std::collections::BTreeSet<Name>>>,
    /// The hits since the record was last taken.
    hits: Arc<Mutex<Vec<DoubtHit>>>,
}

impl GeneratedDoubt {
    /// The predicate for a file whose imports' modules are flagged by `lower_bound` (in the
    /// order of the import index); `imported_inst`: the namespaces in which those modules ran
    /// an instance-name generator (`None`: not recorded by one of them).
    ///
    /// ```
    /// use oxilean_syntax::env::generated::GeneratedDoubt;
    /// use oxilean_syntax::name::Name;
    /// let doubt = GeneratedDoubt::new(vec![true], Some(Default::default()));
    /// let file = |c: &Name| (c.to_string() == "S").then(|| "the file".to_string());
    /// assert!(doubt.possibly_generated(&Name::dotted("S.rec"), &file).is_some());
    /// assert!(doubt.possibly_generated(&Name::dotted("instReprS"), &file).is_none());
    /// assert!(doubt.take_hits().is_empty());
    /// ```
    pub fn new(
        lower_bound: Vec<bool>,
        imported_inst: Option<std::collections::BTreeSet<Name>>,
    ) -> GeneratedDoubt {
        GeneratedDoubt {
            lower_bound: Arc::from(lower_bound),
            imported_inst: imported_inst.map(Arc::new),
            ..GeneratedDoubt::default()
        }
    }

    /// The same predicate with the written auxiliary names of the lower-bound imports (rule
    /// (a)'s narrowing; `None`: not recorded by one of them, then every component below one of
    /// their constants is in doubt).
    ///
    /// ```
    /// use oxilean_syntax::env::generated::GeneratedDoubt;
    /// use oxilean_syntax::name::Name;
    /// let module = |c: &Name| (c.to_string() == "S").then(|| "the module `M`".to_string());
    /// let narrow = GeneratedDoubt::new(vec![true], Some(Default::default()))
    ///     .with_imported_aux(Some(Default::default()))
    ///     .with_imported_extending(Some(Default::default()));
    /// assert!(narrow.possibly_generated(&Name::dotted("S.Free"), &module).is_none());
    /// let wide = narrow.with_imported_aux(None);
    /// assert!(wide.possibly_generated(&Name::dotted("S.Free"), &module).is_some());
    /// ```
    pub fn with_imported_aux(
        &self,
        imported_aux: Option<std::collections::BTreeSet<String>>,
    ) -> GeneratedDoubt {
        GeneratedDoubt {
            imported_aux: imported_aux.map(Arc::new),
            ..self.clone()
        }
    }

    /// The same predicate with the extending structures of the lower-bound imports (`None`:
    /// not recorded by one of them, then an uppercase component below any of their constants
    /// is in doubt).
    ///
    /// ```
    /// use oxilean_syntax::env::generated::GeneratedDoubt;
    /// use oxilean_syntax::name::Name;
    /// let module = |c: &Name| (c.to_string() == "S").then(|| "the module `M`".to_string());
    /// let set = std::collections::BTreeSet::from([Name::dotted("S")]);
    /// let doubt = GeneratedDoubt::new(vec![true], Some(Default::default()))
    ///     .with_imported_aux(Some(Default::default()))
    ///     .with_imported_extending(Some(set));
    /// assert!(doubt.possibly_generated(&Name::dotted("S.X"), &module).is_some());
    /// ```
    pub fn with_imported_extending(
        &self,
        imported_extending: Option<std::collections::BTreeSet<Name>>,
    ) -> GeneratedDoubt {
        GeneratedDoubt {
            imported_extending: imported_extending.map(Arc::new),
            ..self.clone()
        }
    }

    /// Records a structure of the file whose fields Lean flattens from parents.
    pub fn note_extending(&mut self, name: &Name) {
        let user = crate::command::names::private_to_user_name(name);
        if !self.extending.contains(&user) {
            Arc::make_mut(&mut self.extending).insert(user);
        }
    }

    /// The extending structures of the file (what a module summary records), sorted.
    pub fn extending_names(&self) -> Vec<Name> {
        self.extending.iter().cloned().collect()
    }

    /// Records a written auxiliary name of the file (a `where` / `let rec` declaration, a named
    /// parent): each of its string components.
    pub fn note_written_aux(&mut self, name: &Name) {
        let mut n = name.clone();
        while !n.is_anonymous() {
            if let NameView::Str(_, s) = n.view() {
                if !self.written_aux.contains(s) {
                    Arc::make_mut(&mut self.written_aux).insert(s.to_string());
                }
            }
            n = n.get_prefix();
        }
    }

    /// The written auxiliary names of the file (what a module summary records for its
    /// importers), sorted.
    pub fn written_aux_names(&self) -> Vec<String> {
        self.written_aux.iter().cloned().collect()
    }

    /// Rule (a)'s narrowing: can a generator have made the component `s` right below a
    /// constant? Every suffix Lean's generators append below a declared name is a literal that
    /// starts with a lowercase letter or `_` (section 1: `rec`, `casesOn`, `ctorIdx`,
    /// `noConfusion`, `below`, `brecOn`, `inj`, `injEq`, `sizeOf_spec`, `match_<n>`,
    /// `proof_<n>`, `eq_<n>`, `eq_def`, `induct`, `fun_cases`, `mutual`, `_unary`, `_mutual`,
    /// `het`, `elim`, `ofNat`, `ext`, `to<Parent>`, `mk`, `inst…`, the deriving handlers'
    /// `fnPrefix`es, …; the quotations of the handlers, as the `RpcEncodablePacket` of
    /// `Lean/Server/Rpc/Deriving.lean:48,101`, are hygienic: macro scopes, not writable), or a
    /// name the text gives (`where` / `let rec` declarations, `extends h : P`): `s` is shown
    /// free when it starts with an uppercase letter and is none of the written ones.
    ///
    /// Below a structure whose fields Lean flattens from parents (`p` extending), every
    /// component is in doubt: an inherited field (`checkIfShadowingStructureField`,
    /// `Lean/Elab/DeclModifiers.lean:256-264`).
    fn component_possibly_generated(&self, p: &Name, s: Option<&str>) -> bool {
        let Some(s) = s else {
            return true;
        };
        if !s.chars().next().is_some_and(char::is_uppercase) {
            return true;
        }
        if self.written_aux.contains(s) {
            return true;
        }
        let user_p = crate::command::names::private_to_user_name(p);
        if self.extending.contains(&user_p) {
            return true;
        }
        let lower = self.any_lower_bound_import();
        let imported_extending = match &self.imported_extending {
            None => lower,
            Some(set) => set.contains(&user_p),
        };
        if imported_extending {
            return true;
        }
        match &self.imported_aux {
            None => lower,
            Some(set) => set.contains(s),
        }
    }

    /// The namespaces in which the file ran an instance-name generator (what a module summary
    /// records for its importers), sorted.
    pub fn instance_namespaces(&self) -> Vec<Name> {
        self.inst_namespaces.keys().cloned().collect()
    }

    /// The same predicate with a fresh, empty record (one per command of the driver, so that
    /// states shared between files never mix their hits).
    pub fn with_fresh_record(&self) -> GeneratedDoubt {
        GeneratedDoubt {
            hits: Arc::new(Mutex::new(Vec::new())),
            ..self.clone()
        }
    }

    /// `true` when a module of the closure outside the toolchain is imported.
    pub fn any_lower_bound_import(&self) -> bool {
        self.lower_bound.iter().any(|b| *b)
    }

    /// Records that the file ran an instance-name generator in `ns` (`what`: the command).
    pub fn note_instance_generator(&mut self, ns: &Name, what: &str) {
        if !self.inst_namespaces.contains_key(ns) {
            Arc::make_mut(&mut self.inst_namespaces).insert(ns.clone(), what.to_string());
        }
    }

    /// The hits recorded since the last call (and empties the record). A poisoned record is one
    /// hit naming no name: the conclusions it held are not known to be free.
    pub fn take_hits(&self) -> Vec<DoubtHit> {
        match self.hits.lock() {
            Ok(mut h) => std::mem::take(&mut *h),
            Err(_) => vec![DoubtHit {
                name: Name::anonymous(),
                namespace: false,
                generator: "a record the port cannot read".to_string(),
            }],
        }
    }

    pub(crate) fn record(&self, hit: DoubtHit) {
        if let Ok(mut h) = self.hits.lock() {
            if !h.contains(&hit) {
                h.push(hit);
            }
        }
    }

    /// **Possibly generated** (section 3): which generator may have made `name`, or `None` when
    /// the name is shown free. `declared(c)` says who declared the constant `c` when it is the
    /// file's or a lower-bound module's (`Some("the file")`, `Some(module)`), else `None`.
    pub fn possibly_generated(
        &self,
        name: &Name,
        declared: &dyn Fn(&Name) -> Option<String>,
    ) -> Option<String> {
        if name.has_macro_scopes() || name.is_anonymous() {
            return None;
        }
        let user = crate::command::names::private_to_user_name(name);
        let forms: Vec<&Name> = if user == *name {
            vec![name]
        } else {
            vec![name, &user]
        };
        // (a) under a constant of the file or of a lower-bound module, with a component right
        // below it that a generator can have made.
        for form in &forms {
            let mut below: Name = (*form).clone();
            let mut p = form.get_prefix();
            while !p.is_anonymous() {
                // `p ++ s` declared itself (a constant the text gives) is no generator's: the
                // doubt lies one level deeper, where the loop has already looked.
                if let Some(who) = declared(&p).filter(|_| declared(&below).is_none()) {
                    let s = match below.view() {
                        NameView::Str(_, s) => Some(s),
                        _ => None,
                    };
                    if self.component_possibly_generated(&p, s) {
                        return Some(format!("a declaration under `{p}` of {who}"));
                    }
                }
                below = p.clone();
                p = p.get_prefix();
            }
        }
        let comps: Vec<(Name, Option<String>)> = {
            let mut out = Vec::new();
            let mut n = user.clone();
            while !n.is_anonymous() {
                let s = match n.view() {
                    NameView::Str(_, s) => Some(s.to_string()),
                    _ => None,
                };
                out.push((n.get_prefix(), s));
                n = n.get_prefix();
            }
            out
        };
        // (b) `ns ++ inst…`.
        for (ns, s) in &comps {
            if s.as_deref().is_some_and(|s| s.starts_with("inst")) {
                if let Some(what) = self.inst_namespaces.get(ns) {
                    return Some(format!("an instance name in `{ns}` ({what})"));
                }
                let imported = match &self.imported_inst {
                    None => self.any_lower_bound_import(),
                    Some(set) => self.any_lower_bound_import() && set.contains(ns),
                };
                if imported {
                    return Some(format!(
                        "an instance name in `{ns}` (a module outside the toolchain)"
                    ));
                }
            }
        }
        // (c) an auxiliary component.
        let aux = comps.iter().any(|(_, s)| {
            s.as_deref()
                .is_some_and(|s| s.starts_with('_') && s != "_root_")
        });
        if aux {
            return Some("an auxiliary declaration (`mkAuxDeclName`)".to_string());
        }
        // (d) the `ext_iff` sibling.
        if let NameView::Str(pre, s) = user.view() {
            if let Some(base) = s.strip_suffix("_iff").filter(|b| !b.is_empty()) {
                let c = Name::mk_str(pre, base);
                if let Some(who) = declared(&c) {
                    return Some(format!("the `ext_iff` of `{c}` of {who}"));
                }
            }
        }
        None
    }

    /// A namespace in doubt: also a constant of the file or of a lower-bound module itself.
    pub fn namespace_possibly_generated(
        &self,
        ns: &Name,
        declared: &dyn Fn(&Name) -> Option<String>,
    ) -> Option<String> {
        if ns.has_macro_scopes() || ns.is_anonymous() {
            return None;
        }
        if let Some(who) = declared(ns) {
            return Some(format!("an auxiliary declaration under `{ns}` of {who}"));
        }
        self.possibly_generated(ns, declared)
    }
}
