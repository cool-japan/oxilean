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
//! | definitions, theorems, instances: matchers `f.match_<n>` (`Meta/Match/Match.lean:1119`), abstracted proofs `f._proof_<n>` (`Meta/Tactic/AuxLemma.lean:49`: the kind is `_proof` at the pin, so rule (c); `proof_<n>` stays on the lists as Lean's own `isAutoDeclOrPrivate_Internal` has it, `Lean/AutoDecl.lean:33-37`; `mkAuxDeclName` `CoreM.lean:149-153` with the prefix `withDeclNameForAuxNaming f` `Elab/PreDefinition/Basic.lean:125`), `where` / `let rec` auxiliaries `f.go` (`Elab/LetRec.lean:50`), equation and unfold lemmas `f.eq_<n>`, `f.eq_def` (reserved names realized on demand: rule (e) and the table of reserved-name predicates below), functional induction `f.induct`, `f.fun_cases`, `f.mutual_induct` (`Meta/Tactic/FunIndInfo.lean:50-64`), `_unsafe_rec`, `_unary`, `_mutual` of `partial` / well-founded definitions, `opaque` implementations | under `f` | N (the `where` / `let rec` names are recorded, not entered: rule (a)'s narrowing) |
//! | `mkAuxDeclName` without a declaration (`CoreM.lean:102-124`: `<prefix>.<infix>_<n>`, `_aux`, `_proof`, `_auxLemma`, `_example`, …) and the macro-rule and elaborator auxiliaries of `macro`, `elab`, `notation`, the mixfix commands, `syntax … macro_rules` (`_aux_<module>___macroRules_…`) | a component that starts with `_` | N (the `syntax` / `notation` kinds and parser constants themselves: E, [`crate::command::names::syntax_generated_name`]) |
//! | `@[ext]` on a theorem (`Elab/Tactic/Ext.lean:137-143`): `extName ++ "_iff"` beside it | sibling `c_iff` of a constant `c` | N |
//! | private names: `_private.<module>.0 ++ n` of a generated name | the shapes above behind the private prefix | as above |
//! | `initialize` (`initFn` with macro scopes), the hygienic names of every quotation (`_@`, `_hyg`) | names with macro scopes | not writable in the text; the port's own hygienic names are counted by [`crate::frontend`]'s hygiene |
//! | `export` aliases, Batteries' `alias`, `register_option`, `declare_syntax_cat`, `syntax`, `notation`, parser definitions | written names | E |
//!
//! **Names a file generates below a constant it did not declare (step S4v, entry 1).** The dump
//! is complete for what the toolchain declared; a file adds names below the toolchain's
//! constants by three routes, each settled by real Lean (reviewer A's probe
//! `handover/w11-s4t-check/a/probes/P1.out`):
//!
//! (i) **Reserved names.** `isReservedName env n` (`Lean/ResolveName.lean:69-70`) holds when a
//! predicate of `registerReservedNamePredicate` (`:53-58`) does; `checkNotAlreadyDeclared`
//! refuses such a name whether realized or not (`Lean/Elab/DeclModifiers.lean:44-46`), and
//! name resolution counts it as declared (`containsDeclOrReserved`,
//! `Lean/ResolveName.lean:118-121`, used by `resolveQualifiedName`, `resolveExact` and
//! `resolvePrivateName`). Every registration of the pinned source (`isCandidate` on the last
//! component; what the predicate asks of the prefix `p`):
//!
//! | file:line | candidates | the prefix |
//! |---|---|---|
//! | `Lean/Meta/Eqns.lean:99` | `eq_<n>`, `eq_def`, `eq_unfold` | `p` or `privateToUserName p` a safe definition, not a matcher (`declFromEqLikeName`, `:71-80`), and the name exactly `mkEqLikeNameFor` (private when the body is not exposed) |
//! | `Lean/Meta/Match/MatchEqs.lean:834` | `eq_<n>`, `splitter` | `privateToUserName? p` a matcher |
//! | `Lean/Meta/Match/MatchEqs.lean:853` | `congr_eq_<n>` | a matcher |
//! | `Lean/Meta/CongrTheorems.lean:408` | `congr_simp`, `hcongr_<n>` | `env.contains p` (any constant) |
//! | `Lean/Meta/Injective.lean:290` | `hinj` | a constructor |
//! | `Lean/Meta/CtorIdxHInj.lean:58` | `hinj` | `T.ctorIdx` of an inductive `T` |
//! | `Lean/Meta/Tactic/FunInd.lean:1547` | `induct`, `induct_unfolding`, `mutual_induct`, `mutual_induct_unfolding` | a safe definition with structural or well-founded equation information (`isFunInductName`) |
//! | `Lean/Meta/Tactic/FunInd.lean:1550` | `fun_cases`, `fun_cases_unfolding` | a safe definition |
//! | `Lean/Elab/PreDefinition/PartialFixpoint/Induction.lean:411` | `fixpoint_induct`, `coinduct`, `strong_coinduct`, `induct`, `strong_induct`, `mutual_induct`, `strong_mutual_induct`, `mutual_fixpoint_induct` | a `partial_fixpoint` definition (`eqnInfoExt`) |
//! | `Lean/Elab/PreDefinition/PartialFixpoint/Induction.lean:535` | `partial_correctness`, `mutual_partial_correctness` | the same |
//! | `Lean/Meta/Constructions/SparseCasesOnEq.lean:92` | `else_eq` | a sparse `casesOn` (`sparseCasesOnInfoExt`) |
//! | `Lean/Meta/Tactic/BVDecide/Normalize/Enums.lean:383` | `enumToBitVec`, `eq_iff_enumToBitVec_eq`, `enumToBitVec_le`, `eq_cond_enumToBitVec` | `p` or its user name a constant, the name the private `mkRealizedName`; a matcher for `eq_cond_…` |
//! | `Lean/Meta/MethodSpecs.lean:231` | a suffix ending in `_spec` or containing `_spec_` | a `method_specs` instance with that field (`isSpecThmNameFor`, `:149-159`) |
//!
//! Every predicate reads the prefix's own declaration (its kind, its equation information, an
//! attribute's parameter), which the shipped data does not hold (only names and the
//! `protected` / exported flags): **rule (e)** makes a reserved candidate whose prefix is a
//! constant of the set the named gap (also for `congr_simp`, whose predicate the port could
//! answer exactly: not done, a cost of the wide side). In name resolution a reserved name enters
//! as declared, so an identifier `p.eq_1` resolves in Lean where the port's set lacks it: the
//! resolution sites that note their misses ask rule (e) as well. Realizing a reserved name
//! registers no namespace (reviewer A's probe, `P1.out` lines 14-17; fixture `pl_gen_openrsv`).
//!
//! (ii) **Attributes and commands that declare names below an existing constant**, found from
//! the attribute handlers' `add` functions and the command elaborators that call `addDecl`:
//!
//! | attribute or command (file:line) | names | visible in the text |
//! |---|---|---|
//! | `ext` (`Lean/Elab/Tactic/Ext.lean:121-166`, registered `:181`) | `S.ext`, `S.ext_iff` for a structure `S`; `thm_iff` beside a theorem `thm` | yes: `attribute [ext] c`, `@[ext]` on a declaration |
//! | `gen_constructor_elims` (`Lean/Meta/Constructions/CtorElim.lean:67-78`, `:237`) | `T.ctorElimType`, `T.ctorElim`, `C.elim` | yes |
//! | `method_specs` (`Lean/Meta/MethodSpecs.lean:117,130-131,178`) | `inst.<field>_spec`, `…_spec_<n>` (reserved, rule (e)) | yes |
//! | `server_rpc_method` (`Lean/Server/Rpc/RequestHandling.lean:122,136,142`) | `m._rpc_wrapped` (rule (c)) | yes |
//! | `computed_field` machinery (`Lean/Elab/ComputedFields.lean:109,141`) | `T._impl`, `…casesOn._override` (rule (c)) | yes |
//! | `simproc`, `grind` propagators (`Lean/Meta/Tactic/Simp/Simproc.lean:390`, `Lean/Meta/Tactic/Grind/PropagatorAttr.lean:50`) | `mkFreshUserName`: macro scopes, not writable | yes |
//! | `simp`, `grind` and the other attributes that realize equation lemmas | reserved names (rule (e)) | yes |
//! | `deriving instance C for T` (`Lean/Elab/Deriving/Basic.lean`; `DecidableEq` on an enumeration: `Lean/Elab/Deriving/DecEq.lean:221-269`) | `T.ofNat`, `T.ofNat_ctorIdx`; the instance in the current namespace (rule (b)) | yes |
//! | `gen_injective_theorems% T` (`Lean/Elab/GenInjective.lean:15`) | `C.inj`, `C.injEq` below the constructors of `T` | yes |
//! | `#eval`, `run_cmd`, `run_elab`, `run_meta` (`Lean/Elab/BuiltinEvalCommand.lean:86-225`) | auxiliary `_eval` names (rule (c)) | yes |
//! | (third run) the documentation attributes `doc_role`, `doc_code_block`, `doc_directive`, `doc_command` (`Lean/Elab/DocString.lean:682`; registered `:977,1025,1128,1179`, the `builtin_` forms `:1004,1053,1157,1205`) and `doc_inline_md`, `doc_block_md` (`:1250`; `:1258,1278`, `:1268,1288`) | `c.getArgs`; `c.mdRenderer` | yes |
//! | (third run) the parser attribute hooks (`Lean/ParserCompiler.lean:93,153-161`; the names `Lean/PrettyPrinter/Formatter.lean:77`, `Parenthesizer.lean:132`) | `c.formatter`, `c.parenthesizer` for a parser definition of the current file under any parser attribute, and for the parser definitions of the file its value names; an imported constant only under `run_parser_attribute_hooks` / `run_builtin_parser_attribute_hooks` (`:100`, `:160`) | yes for the constant the attribute is written on; NOT for the constants a forced compilation reaches through the value (open) |
//!
//! **Rule (f)**: the tracker records the constants such an attribute (`ext`,
//! `gen_constructor_elims`, `method_specs`; since the third run the six documentation
//! attributes with their `builtin_` forms and the two forcing parser-hook attributes) or command (`deriving instance`,
//! `gen_injective_theorems%`) is applied to, every constant the written identifier can name
//! (`ContextTracker::note_touched_constants`); module summaries carry them (`touched`, format
//! 17); rules (a) and (d) then hold below and beside them as below a constant of the file. An
//! import of a module outside the toolchain whose summary does not record them makes every
//! constant touched.
//!
//! (iii) **Inherited fields.** `checkIfShadowingStructureField`
//! (`Lean/Elab/DeclModifiers.lean:256-264`, called by `mkDeclName`) refuses `S.f` for every
//! field of `getStructureFieldsFlattened env S`, inherited ones included, which are no
//! constants (`syntax (name := Monad.pure)`). For the file and the modules outside the
//! toolchain the extending set of rule (a) answers, and since the third run of the step the
//! structure's record where the port could follow its parents (below). **Rule (g)**, exact
//! since the third run (item 3): the structure flag and the flattened fields of the
//! toolchain's structures are shipped data ([`super::structures`],
//! `data/core.structures.jsonl`: the entries of Lean's `structureExt` and the answers of
//! `getStructureFieldsFlattened`, regenerated from real Lean by `tools/lean-grammar-dump`,
//! `tests/structures_table.rs`). A declaration name `C.s` below a toolchain constant `C` is
//! the named gap exactly when `C` is a structure of the table and `s` one of its flattened
//! fields, which is where Lean refuses the name; below every other toolchain constant (an
//! inductive type that is no structure included) and for every other component the name is
//! no field. Only at the declaration-name sites ([`AbsentSite::DeclName`],
//! [`AbsentSite::ParserDef`], [`AbsentSite::KindName`]), as a field is no constant and name
//! resolution never meets it. Real Lean: `pl_gen_field`, `pl_gen_tcfield`. (The port names
//! the gap where Lean refuses; the refusal itself with Lean's message is not ported.)
//!
//! **The fields a structure gets from written parents (third run, item 2).** Which names
//! Lean refuses below a structure `S` with parents follows from the field names alone:
//! `getStructureFieldsFlattened S` (the subobject projections and the fields below them) and
//! the projection `S.toP` of every direct parent (a constant also for a parent whose fields
//! were copied, `mkCoercionToCopiedParent`, `Lean/Elab/Structure.lean:1410-1441`). The port
//! computes both as Lean's structure elaborator does ([`super::structure_parents`], a port of
//! `withParents`, `withStruct`, `withStructFields`, `withStructField`,
//! `Lean/Elab/Structure.lean:640-912`: a parent is a subobject unless one of its fields is
//! there already, or it has none while the constructor has a field) from the written field
//! names and the records of the parents: of the file (the tracker's
//! `ContextTracker::structure_record`, kept in [`GeneratedDoubt::note_structure`]), of an
//! imported module (its summary's `decl_structs`, format 20), of the toolchain (the shipped
//! table). A parent is followed only where its head identifier resolves to exactly one
//! constant, no candidate the resolution passed over may have been generated, and that
//! constant is a structure with a record. Below a structure with such a record a component
//! is in doubt exactly when it is a flattened field, a direct parent's projection, on the
//! closed list of a structure, a conditional member, or a written auxiliary name (lowercase
//! and uppercase alike); every other name is free. A structure whose parent the port cannot
//! place (an abbreviation that unfolds to a structure, a local variable, an overloaded or
//! possibly generated name, a parent form other than an application of an identifier) keeps
//! every name below it in doubt, as before (the wide side: `pl_gen_parentsabbr`). The port's
//! own check of the derivation: every one of the 198 toolchain structures with parents,
//! elaborated again from its parents and new fields, gives the record Lean stored for it
//! (unit test `the_toolchain_structures_elaborate_to_their_records`). Real Lean:
//! `pl_gen_parents` (a diamond, a named parent, a toolchain class as parent),
//! `pl_gen_parentscopy`, `pl_gen_parentsanc`, `pl_gen_parentstc`, `pl_gen_parentsimp` (the
//! two-module case); planted `FrontendFault::InheritedSetDropped`.
//!
//! Generators of user code (Mathlib's `@[simps]`, `@[to_additive]`, `initialize_simps_projections`,
//! …) are outside this table: rule E (the crate-private `frontend::usercode`) already makes them a gap (or
//! the caller's opt-in Assumed, whose assumption is stated in full: user code left the parser's
//! tables alone AND declared no name or namespace that a later conclusion of the port tests).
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
//! | `env::names::resolve_global_name` and every caller (`command::macro_eval` antiquotation terms, B1; attribute targets; the class and type names of instances and derivings; alias targets; `export`) | an identifier is unknown, or one candidate | resolves to the generated constant, or ambiguous |
//! | `env::context::open` (`open` in all its forms, `open … in`, `export`) and the engine's activation of `open … in` (`parser::resolve_namespace`) | `unknown namespace`: the whole command is dropped | the namespace is opened (finding A-F2) |
//! | importers: the declarations and namespaces of a module summary | as above, in the importer | as above |
//!
//! # 3. The rule
//!
//! A conclusion from absence is taken only where the name or namespace is **shown free**: Lean
//! cannot have generated it in the file so far, nor in a module of the import closure outside the
//! toolchain. The toolchain's own set is complete for what the toolchain declared (it is the
//! dump), not for what a file adds below the toolchain's constants: rules (e), (f) and (g)
//! (section 1, step S4v). A site that concludes from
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
//! name and by itself. **A name with macro scopes** (a macro's template writes them; step S4w,
//! package 10, rule R-10) is tested as the name without its scopes, among the constants and the
//! records of the same scopes: module `scoped`, with what is not asked there and why (before the
//! package: "is not tested (it cannot be written)", which was untrue).
//!
//! - (e) (step S4v) the name is a reserved candidate whose prefix is a constant of the set
//!   (section 1 (i); [`DoubtRule::Reserved`]); the number of a numbered shape (`eq_<n>`,
//!   `hcongr_<n>`, `congr_eq_<n>`) is read by [`super::decls::string_is_nat`], the port of
//!   `String.isNat` with its digit separators (fifth run, finding A3: `Nat.pred.eq_1_0`,
//!   `Nat.pred.hcongr_1_0`, `fR.eq_1_0` are reserved; real Lean `pl_gen_isnat`,
//!   `pl_gen_isnathc`, `pl_gen_isnatdef`; planted `FrontendFault::NumberSeparatorsUnchecked`).
//!   **Every place of `src/` that reads a number in a name** (the digit tests, fifth run):
//!
//! | place | what Lean decides there | the port's test |
//! |---|---|---|
//! | `env::decls::is_reserved_name_candidate` (rule (e); through it `reserved_component` of the definition, inductive and parentless lists) | `String.isNat` (`Lean/Meta/Eqns.lean:58-59`, `Lean/Meta/CongrTheorems.lean:396-397`, `Lean/Meta/Match/Basic.lean:316-317`) | [`super::decls::string_is_nat`]: equal (narrower before the fifth run: repaired) |
//! | `aux_indexed` (`match_<i>(_<j>)*`, `proof_<i>…` below a definition and an inductive type) | no test: the generator's own name, `mkAuxDeclName` / `mkUniqueName` with `Name.appendIndexAfter` of a `Nat` (`Lean/CoreM.lean:102-128,149-153`), `toString` of the index: digits only | ASCII digits per index: equal on every name a generator makes, wider (leading zeros) |
//! | the indexed names of `inductive_listed` (`rec_<n>`, `below_<n>`, `brecOn_<n>`) | no test: `Name.appendIndexAfter` of a `Nat` (nested and mutual auxiliary recursors) | ASCII digits: equal, wider (leading zeros) |
//! | `name::text` (`String.toName`, the dump's names) | Lean's reader of name text (`Init/Meta/Defs.lean`: a run of `isDigit` is a numeric component) | not a decision about a generated or reserved name |
//! | `grammar::natives::is_record_lambda` | the dump's own ids (`owner#k`) | not a name of Lean's environment |
//! | `command::names` (`mkUnusedBaseName`'s counter, the kind name's `_<n>`) | makes names, tests none (`Lean/Elab/Util.lean` `mkUnusedBaseName`: `base_<i>` with `toString i`) | makes them as Lean does; asks each candidate (rule (a) to (g)) |
//! - (f) (step S4v) rules (a) and (d) below and beside a constant a declaring attribute or
//!   command was applied to (section 1 (ii); [`DoubtRule::Touched`]). Lean resolves the written
//!   target as an identifier (`realizeGlobalConstWithInfos` of `elabAttr`,
//!   `Lean/Elab/Declaration.lean:323`; `realizeGlobalConstNoOverloadWithInfo` of the
//!   `deriving instance` and `gen_injective_theorems%` targets,
//!   `Lean/Elab/Deriving/Basic.lean:364`, `Lean/Elab/GenInjective.lean:17`: the candidates of
//!   `resolveGlobalName` without a field access, `filterFieldList`,
//!   `Lean/ResolveName.lean:376-379`; with several candidates the attribute is applied to
//!   each, the two commands report an ambiguity). **The touched set since the sixth run** is
//!   an enumeration of the names Lean's resolution can ASK for the whole identifier, at every
//!   stage and whatever an earlier stage found, which does not depend on what the port holds
//!   (`env::names::resolution_asks`, with the stage table and the source line of each stage:
//!   the namespace walk, the exact name and `_root_`, the private forms, every open
//!   declaration, simple with its `hiding` list, explicit and renaming, and the `export`
//!   aliases), beside the prefixes of the current namespace and the simple opens as before.
//!   The fifth run (finding A1) took the names the port's own stopping resolution asks and
//!   argued that the port stops no earlier than Lean because its set is a lower bound of
//!   Lean's environment. That sentence is removed: the set is NOT a lower bound, the port
//!   holds constants Lean refused (a declaration whose name is an inherited field, a type with
//!   a member Lean refuses, in general any declaration Lean rejects for a reason the port does
//!   not port), and behind one the port stopped where Lean went on (finding F1 of the check of
//!   the fifth run; real Lean: `pl_gen_touchref`, `pl_gen_touchreftwice`,
//!   `pl_gen_touchrefexport`; planted `FrontendFault::TouchedStopsAtFirstHit`, the fifth
//!   run's behaviour, caught by these three and by none of the fifth run's four). What the
//!   enumeration takes from the port and not from the text: the alias table and the open
//!   declarations. The sixth run said that Lean holds no other entry than the port's without a
//!   named gap; that was untrue: the port's entries come from a resolution that stops at a
//!   constant Lean may have refused, and behind one Lean's entry is another. Since the seventh
//!   run the enumeration reads every entry Lean can have beside the port's (section 4,
//!   `lean_opens` and `lean_view`; real Lean: `pl_gen_tblopen`, `pl_gen_tblexport`); an entry
//!   the port holds and Lean lacks only adds names. Where an import outside the
//!   toolchain records no touched constants the rule is wide as before (every constant
//!   touched). Real Lean for the forms of the fifth run: `pl_gen_touchopen` (also under the
//!   opt-in), `pl_gen_touchopeniff`, `pl_gen_touchexport`, `pl_gen_touchrename` (planted
//!   `FrontendFault::TouchedCandidatesDropped`: the enumeration dropped); `pl_gen_touchderiv`
//!   and `pl_gen_touchpriv` are answered by real Lean but pin neither fault (the first is on
//!   the inductive list, the second is touched by the prefixes of the namespace alone).
//!   **The recorders that feed a rule from the text** (the siblings, fifth and sixth run):
//!
//! | recorder (`env::context`) | what it records | resolution it uses | verdict |
//! |---|---|---|---|
//! | `note_touched_constants` → `note_touched` (rule (f)) | the target of a declaring attribute or command | none of the port's: the enumeration of what Lean's resolution can ask (`env::names::resolution_asks`) | narrower before the fifth run (A1) and behind a constant Lean refused in the fifth (F1): repaired in the sixth; wider: it tests no presence, but it read the port's own open declarations and aliases, tables a stopping resolution over the port's set had built, until the seventh run (section 4) |
//! | `register_declarations` → `note_declarer`, `note_kind`, `note_structure` | the declared constants and members | none: a declaration name is `curr ++ id` (`mkDeclName`, `expandDeclId`), not resolved | equal |
//! | `note_instance_generators` → `note_instance_generator` (rule (b)) | the namespaces an instance or a `deriving` may name into | none: the current namespace and the declared names' prefixes | wider (the whole namespace) |
//! | `note_written_aux_names` → `note_written_aux`, `note_extending`, `note_parentless` | `where` / `let rec` names, named parents, structures with parents or none | none: `declName ++ id` (`Lean/Elab/LetRec.lean:50`), the declaration's own name | equal |
//! | `structure_record` (the parents of a structure) | the record of flattened fields | [`super::names::resolve_global_name`] over [`super::names::NotingDecls`], and the certainty of its hit (since the sixth run, corrected in the seventh): a constant of a toolchain module that the text names, or any other constant with no other name of the enumeration held or in doubt (module documentation of `env::context::structs`; finding F2: real Lean `pl_gen_parentref`, `pl_gen_parentrefopen`, control `pl_gen_parentown`; planted `FrontendFault::ParentFirstHitTaken`) | narrower in the third to fifth run behind a structure Lean refused (F2): repaired in the sixth; equal where a record is made, otherwise the wide rule of step S4t |
//! | the class tables (`frontend::driver::plain_checks`, steps S4p, S4q) | whether a head names a class | [`super::names::resolve_global_name`] with every open form | narrower: a candidate the resolution passes over is not asked (since steps S4p, S4q; open: the README's item, resolution sites outside the rule) |
//! - (g) (step S4v) at a declaration-name site, `C.s` for a flattened field `s` of a
//!   toolchain structure `C` (section 1 (iii), the shipped structure table;
//!   [`DoubtRule::InheritedField`]).
//!
//! Every hit names the rule ([`DoubtRule`]) and the site ([`AbsentSite`]); its text names
//! the generator as far as the rule knows it (finding B-F9, step S4v): rule (a) the declarer of
//! the constant above it, with the command for a constant of the file ("a declaration under
//! `p` of the file (`Lean.Parser.Command.structure`)", recorded by the tracker) and the module
//! for one of a module outside the toolchain (summaries do not record the command: not done),
//! (b) the command, (c) the auxiliary component, the name above it and its declarer, (d) the
//! constant and its declarer, (e) the prefix, (f) the attribute or command, (g) the type.
//!
//! **The sites under the rule (steps S4t and S4v).** Each concludes from absence through
//! [`super::names::Declarations::note_absent`] with its [`AbsentSite`]:
//! - `command::syntax_cmd` (the name checks of `syntax (name := …)` and the forms that expand to
//!   it, syntax abbreviations; A-F1): [`AbsentSite::DeclName`];
//! - every namespace test (by the public name only; the private form is not asked, finding A2
//!   of the check of this step, open: the README's list) (the tracker's `resolve_ns_core` for `open` in all its forms and
//!   `export`, the engine's `open … in` through [`super::StateEnv`]'s `is_namespace`; A-F2):
//!   [`AbsentSite::Namespace`];
//! - the identifiers of a macro's terms that resolve to nothing (the driver's resolver of a
//!   definer's antiquotation terms, also for the bodies of `@[macro k] def`; B1 of the S4b
//!   review): the namespace candidates `ns'' ++ id` of `resolveGlobalName` and `id`
//!   ([`AbsentSite::MacroIdent`]); the candidates of the open declarations and of the aliases
//!   are not asked there (finding B-F11): the state is safe all the same, an unknown identifier
//!   of a macro's term is the rules error (`command::cmd_macro`) and no generated constant has
//!   a type the closed set of terms accepts;
//! - (S4v, B-F1) the resolution of a parser name (`StateEnv::resolve_parser_name`): every
//!   candidate the resolution passes over, through [`super::names::NotingDecls`]
//!   ([`AbsentSite::ParserName`]);
//! - (S4v, A-F4 = B-F2) the generated kind names (`command::names::mk_unused_base_name`,
//!   `syntax_generated_name`): the name accepted as free ([`AbsentSite::KindName`]);
//! - (S4v, B-F3, A-F7) the name of a parser definition (`command::pdef::decl`):
//!   `checkNotAlreadyDeclared` ported (a name the set holds: Lean's refusal, nothing enters,
//!   the old value stays; only where the set is a lower bound, mode N), a free name asked
//!   ([`AbsentSite::ParserDef`]);
//! - (S4v, B-F5) `resolveId` of `open N hiding x`, `open N renaming x → y`, `open N (x)` and
//!   `export N (x)` (the tracker's `env::context::open`): every miss, through
//!   [`super::names::NotingDecls`] ([`AbsentSite::OpenId`]).
//! - (S4v, fourth run) the name of Batteries' `alias` of a description constant
//!   (`command::pdef::decl_alias`; `mkDeclName` and `checkNotAlreadyDeclared`,
//!   `Batteries/Tactic/Alias.lean:190,208`): before, it entered its name after a bare
//!   `contains`; now the port of `checkNotAlreadyDeclared` of the parser definitions runs
//!   there (the other form of the name: Lean's refusal; a free name asked,
//!   [`AbsentSite::AliasName`]). Real Lean: `batteries_alias/use/u_gen_rec.lean` (`GS.rec`
//!   below a structure), `u_gen_match` (`dm.match_1`), `u_gen_reserved` (`Nat.pred.eq_def`),
//!   `u_gen_field` (`GP.x`, inherited), `u_gen_priv` and `u_gen_privrev` (the other form both
//!   ways), each with a free control that registers; planted
//!   `FrontendFault::AliasNameUnchecked`;
//! - (S4v, fourth run, a sibling found by the search below) the two `def` commands
//!   `declare_syntax_cat c` elaborates (`Lean/Elab/Syntax.lean:294-323`: the quotation parser
//!   `c.quot` with `@[term_parser]`, and `Lean.Parser.Category.c`): before, the quotation
//!   parser was registered with no test at all; now each runs the same check
//!   (`command::category`; a refusal is Lean's logged error and the rest of the command stays,
//!   a free name is asked at [`AbsentSite::DeclName`]). Real Lean: `pl_gen_catquot` (after
//!   `def foocat.quot` the quotation parser is refused and `` `(foocat| x)`` is read by
//!   `Lean.Parser.Term.dynamicQuot`: the port read it with `foocat.quot`, a wrong tree in a
//!   known state), `pl_gen_catquotpriv` (the private form); planted
//!   `FrontendFault::CategoryDeclsUnchecked`.
//!
//! **Every place that enters a name into the declarations, the kinds or the parser tables of
//! a file (step S4v, fourth run; found by the uses of `DeclaredConst`, `add_const`,
//! `add_alias`, the `parsers`, `categories` and `aliases` of a command's effect, and read one
//! by one; the check of this step did not read `initialize`, `register_option`,
//! `register_simp_attr`, `binder_predicate`, `declare_simp_like_tactic`,
//! `declare_config_elab`, the toolchain macros or the unexpander names one by one: the table
//! is not shown complete for those).**
//!
//! | place | what it enters | verdict |
//! |---|---|---|
//! | `command::syntax_cmd` (`syntax (name := …)`, syntax abbreviations, the forms that expand to them) | the syntax's constant and parser | asks: `contains`, then [`AbsentSite::DeclName`] |
//! | `command::names` (`mkUnusedBaseName`, the generated kind names) | the kind name | asks: [`AbsentSite::KindName`] |
//! | `command::pdef::decl` (parser-typed definitions) | the definition's constant and its parser registrations | asks: `checkNotAlreadyDeclared` ported, [`AbsentSite::ParserDef`] |
//! | `command::pdef::decl_alias` (Batteries' `alias` of a description) | the alias constant | needed it: repaired in the fourth run ([`AbsentSite::AliasName`]) |
//! | `command::category` (`declare_syntax_cat`) | `c.quot` and its term parser, `Lean.Parser.Category.c` | needed it: repaired in the fourth run ([`AbsentSite::DeclName`]); the category itself is the category table's (`addParserCategory` asks that table, as the port does) |
//! | `command::pdef::alias` (`register_parser_alias`) | an entry of the parser-alias table | cannot be reached by a generated name: Lean's `registerAliasCore` asks only that table (`Lean/Parser/Extension.lean:187-191`), which no generator writes |
//! | `env::context::open` (`export N (x)`) | an alias of the declaration set | Lean asks nothing either: `elabExport` adds the alias without `checkNotAlreadyDeclared` (`Lean/Elab/BuiltinCommand.lean:303-315`) |
//! | the tracker's `register_declarations` (`env::context`: every declaration command, the constants of `syntax` and syntax abbreviations) | the declared names and their members | asks the presence (`refused_as_declared`: the name, its private form, the user name of a private one): the tracker enters nothing of a declaration that Lean refuses because its own name, its private form or its user name exists. A `protected` atomic name at the root and a universe name without a use are named gaps since step S4w, part B (module `refused` of `env::context`). It does not port the member checks (a constructor or field name already declared, a field written twice, another member of the same `mutual` block) and enters such declarations whole: open (the README's list, A4 = B-G2, B-G3). A declaration without members whose name is an inherited field is refused by Lean, which holds no constant of that name; the port holds one (reviewer B's `q2/Q2C.out`). It changes a tree: the port's resolution stops at it where Lean's goes on (probe R1 case B of the check of the fifth run, fixture `pl_gen_touchref`); since the sixth run the touched set and the parents of a structure no longer conclude from such a hit; the other resolving sites do, as in the landed step S4t (the README's list of routes that exist today). A second declaration of a name is Lean's refusal only where a module of the TOOLCHAIN declares the name (`pl_gen_redeclimp`); where the first declaration is the file's or that of a module read from its text, Lean may have refused the first and accept the second (real Lean: `pl_gen_redecl`, `pl_gen_sumredecl`), so the tracker records the named gap ([`DoubtRule::Redeclared`]) and enters nothing: repaired in the sixth run (the route had been opened by `refused_as_declared` in the second run of this step) |
//! | `command::layer` (the sub-commands of one command) | the effects above, for the next sub-command | applies effects that were checked where they were made |
//! | `frontend::layered`, `frontend::decls` | the imported modules' declarations | not the file's own entries (summaries, the toolchain dump) |
//!
//! Whatever row a constant of the file belongs to, the tracker's set takes it at ONE place,
//! `ContextTracker::enter_const` (eighth run): the declared name, its members (constructors,
//! fields, projections, `mk`, the recursor) and the constants of syntax commands. A name that is
//! held there already loses its kind and its structure record for good, because the text does
//! not show which of its declarations Lean holds (`pl_gen_memberlate`, `pl_gen_memberfield`;
//! across an import `pl_gen_memberlateimp`).
//!
//! **The other sites, examined (step S4v, instance 2), by the uses of `resolve_global_name`**:
//! - the pre-resolution of the toolchain's quotations (`frontend::toolchain_macros`:
//!   `DefScope::resolve`, `resolve_in_options`) runs in the declaration set of the toolchain
//!   module that defines the quotation (`toolchain_decls("Lean.Linter.Sets")`, the options
//!   module), the dump's and complete: no file is elaborated before it, so that resolution
//!   concludes nothing from a name a file adds. The names the expanded forms DECLARE
//!   (`register_option`'s `initialize name : Lean.Option …`; the category constant and the
//!   `quot` name of `declare_syntax_cat` are under the rule since the fourth run, above) are a
//!   different question, the one of the next item;
//! - declaration commands in general (`def`, `theorem`, `initialize`, `unif_hint`, the expanded
//!   `register_option`, Lake's facet and opaque-type macros, …): the tracker enters their names
//!   without `checkNotAlreadyDeclared`. No site concludes "free" there, but where Lean refuses
//!   the name (a reserved name, an inherited field, a generated name), Lean's environment does
//!   not hold the constant the port's set then holds: a later conclusion from its PRESENCE can
//!   differ (not examined further, no fixture);
//! - concluding from absence, NOT under the rule yet (each takes "exactly one candidate"
//!   `[(c, [])]`, or "no candidate", where a generated constant `ns ++ id` or an open
//!   declaration's candidate would make Lean's resolution ambiguous or another constant; the
//!   identifiers are written class heads, attribute targets and parser names, so a generated
//!   lowercase / `_` / `inst…` component must be written in the text to meet them; no fixture
//!   answered by real Lean yet): `frontend::driver::plain_checks` (`no_class`, `user_type`,
//!   `toolchain_class`: the class heads of variables and instances; `undecided_parser_name`),
//!   `frontend::driver::effects` (`note_initializer`: initializer targets; the attribute
//!   targets of `realizeGlobalConstNoOverloadWithInfo`; the simproc and `macro` attribute
//!   constants; the parser-type test of a parser definition's type), `command::layer` (the
//!   layered declarations of a parser name), `command::pdef::elab` (`resolve_global_in`:
//!   identifiers in the bodies of parser definitions; its use for a macro's terms notes the
//!   namespace candidates, above), `command::pdef::ty` (`type_of_term`),
//!   alias targets (`command::pdef::decl_alias`); found by the uses of
//!   the declaration set (`contains`, `has_decl`, `contains_new_name`, `contains_const`) as
//!   well: the own name of Batteries' `alias` (`command::pdef::decl_alias`: under the rule
//!   since the fourth run, above), the `.c` mapping argument of a
//!   parser-definition body (`command::pdef::elab`, `unknown constant` when absent), the
//!   driver's handler environment (`frontend::driver::effects`, the `contains` of a text
//!   evaluation), and the rendering of a constant in a message (`command::env`, the private
//!   form when absent: message text only); inputs for three kinds of the list
//!   (`pl_gen_site_varclass`, `pl_gen_site_attr`, `pl_gen_site_pdefbody`) are written, not
//!   answered (alias targets need Batteries, outside the plain fixtures: no input). Instance 3
//!   tried the wrapper of the parser-name site ([`super::names::NotingDecls`]) at all of
//!   them and took it back: at the driver it made the control `pl_gen_openrsv` a gap at its
//!   first command (`#check @Nat.min.eq_def`: the user-code scan of every command resolves
//!   every identifier, and a reserved name below a toolchain constant is a doubt), so every
//!   reference to `f.eq_def`, `S.rec`, `S.casesOn` would cost its file; in `command::pdef` it
//!   added a hit `f.term` at `pl_gen_kindwhere`'s `syntax` command ahead of the kind-name
//!   hit, which hides the planted fault `KindNameLoopUnchecked`. These sites need an exact
//!   argument per question instead (each asks whether the resolved constant is of a kind a
//!   generated constant is never: a class of the table, a type the file declared, a simproc,
//!   a constant with macro code, a `ParserDescr`; a generated candidate can then change the
//!   answer only by making the resolution ambiguous or by being the only candidate), not
//!   done;
//! - the `private`, `protected` and `_root_` forms (examined in step S4v, instance 3, against
//!   `Lean/ResolveName.lean:100-182` and `Lean/Elab/DeclModifiers.lean:30-55`): `_root_` is
//!   removed before any question is asked (`resolveExact` `:174`, `replace_prefix` in
//!   `env::names::resolve_exact`; `mkDeclName` in `command::syntax_cmd::decl_name` and
//!   `command::pdef::decl::decl_names`), so the tested name is the declared one; a private
//!   name is tested by its user name and by itself (rule (a) to (d) through
//!   `private_to_user_name`, rule (e) by both prefixes as `checkNotAlreadyDeclared` asks
//!   `isReservedName` of `privateToUserName declName` and of `mkPrivateName env declName`,
//!   `:44`), and a miss of `resolvePrivateName` goes through the same `contains_decl` the
//!   noting wrapper records; `protected` only removes candidates from Lean's resolution (an
//!   atomic `id` skips a protected `ns ++ id` and protected aliases, `:153-156`, `:107`): a
//!   generated protected constant (`S.casesOn`, `S.rec`) that the port notes as a doubt at a
//!   resolution site is one Lean may not even consider, so the doubt there is wider than Lean
//!   (a cost, not a wrong state; it is not narrower as far as the port's hits are Lean's: a
//!   hit on a constant of the file that Lean refused stops the port where Lean goes on, the
//!   presence class of the README). What that examination missed, found with
//!   real Lean in the third run (third instance): `checkNotAlreadyDeclared` asks the OTHER
//!   form of a declaration name as well, the private form `mkPrivateName env declName` of a
//!   public name (`:44-49`) and the user name of a private one (`:50-55`), and the names Lean
//!   generates below a private constant are private names. After `private def foo` Lean
//!   refuses `syntax (name := foo)`; below a private structure `PS` it refuses the public
//!   `PS.casesOn`, below a private definition `g` with a `match` the public `g.match_1`;
//!   after `def pubc` it refuses `local syntax (name := pubc)`; the port registered each in a
//!   known state. The declaration-name sites ([`AbsentSite::DeclName`],
//!   [`AbsentSite::ParserDef`], [`AbsentSite::KindName`]) now ask the other form too (the
//!   constant, rules (a) to (d) and (f), rule (e); `FileDecls::record_absent` of
//!   `env::decls`): a hit is the named gap with [`DoubtRule::PrivateForm`]. Fixtures
//!   `pl_gen_privconst`, `pl_gen_privgen`, `pl_gen_privmatch`, `pl_gen_privrev`; planted
//!   `FrontendFault::PrivateFormUnchecked`.
//!
//! A first version of S4t asked the predicate in every `contains` of
//! [`super::FileDecls`]; on the crate's own real-Lean fixtures it turned known states with
//! Lean's trees into gaps in seven test binaries (lowercase or `_` components below parser
//! constants and namespace-constants of the file): those sites need entry 4's exact suffix
//! lists per kind of constant before they can be put under the rule without that cost.
//!
//! **Entry 4 of step S4v, the rule (fourth instance; real Lean: `pl_gen_structfree`,
//! `pl_gen_structaux`, `pl_gen_nsparent`, `pl_gen_structext`, `pl_gen_structattr`, reviewer
//! B's probe case G).** The tracker records every `structure` / `class` without parents
//! ([`crate::env::context::parentless_structure`], [`GeneratedDoubt::note_parentless`]; not
//! for a declaration Lean refuses as already declared), with the conditional members `S.ext`,
//! `S.ext_iff` under `@[ext]` and `S.ofNat`, `S.ofNat_ctorIdx` with a `deriving` clause;
//! summaries carry both (`parentless`, `parentless_extra`, format 18). On rule (a)'s pass over
//! the declared constants a lowercase component right below such a structure is in doubt only
//! when it is on the closed list (`parentless_component_generated`), a conditional member, or
//! a written auxiliary name; rule (f)'s pass never uses the list (`attribute [ext] S` later in
//! the file: `pl_gen_structattr`); rules (c) and (e) are unchanged (`L.congr_simp` stays a
//! gap). A namespace test drops the extending clause (B-F8, the argument at
//! `component_possibly_generated`). Planted `FrontendFault::ParentlessConditionDropped`,
//! `ClosedListOnTouched`. The reading behind the list: below a structure `S` without parents, the names a
//! generator of the pinned source puts right below `S` are, by the generators' own lists:
//! the kernel's `rec` (and `rec_<n>` of nested occurrences, `Elab/MutualInductive.lean:1249`);
//! `mkAuxConstructions` (`Elab/MutualInductive.lean:1546-1561`): `casesOn`
//! (`AuxRecursor.lean:16,21`), `recOn` (`:17,22`), `ctorIdx`, `ctorElimType`, `ctorElim`
//! (`Meta/Constructions/CtorElim.lean:67,70`), `noConfusionType`, `noConfusion`
//! (`Meta/Constructions/NoConfusion.lean:53-54,294`), `below`, `brecOn` (`AuxRecursor.lean:18-19,
//! 23-24`; `below_<n>`, `brecOn_<n>` of nested occurrences, `Meta/Constructions/BRecOn.lean:127-128,
//! 324-325`); `mkSizeOfInstances` (`_sizeOf_<n>`, `_sizeOf_inst`: rule (c),
//! `Meta/SizeOf.lean:170,439`); the constructor and the projections (written, entered);
//! `ext`, `ext_iff` under `@[ext]` (rule (f) / (d)); reserved names: `congr_simp`,
//! `hcongr_<n>` below any constant (rule (e)); and, not excluded by this reading, `match_<n>` /
//! `proof_<n>` of auxiliary declarations made while `S` is the declaration being elaborated
//! (`Term.withDeclName view0.declName`, `Elab/MutualInductive.lean:1567`) and the `_functor`
//! postfix of coinductive views (`Elab/Coinductive.lean:120`: `_`, rule (c)). Everything else
//! deeper lies below a constructor or a field. A namespace below a structure whose parents are
//! all subobjects: namespaces come only from `registerNamePrefixes` of added constants
//! (`AddDecl.lean:59-72,122`) and an inherited subobject field is no constant (finding B-F8).
//! The cost before the rule (measured from the run tables of S4s and S4t): with the
//! kind list 7,121 rows behind `Batteries.Linter.env_linter` and 28 behind
//! `ImportGraph.Lake.WorkspaceSummary.WorkspaceModel`; without it 424 and 28; 0 in the plain
//! runs; the rows the rule brings back are measured by the full runs (not run yet).
//!
//! **Declarations Lean refuses (point 3 of the second run; corrected in the fifth run by
//! finding B-G4 of the check of this step).** `checkNotAlreadyDeclared` refuses a declaration
//! whose name exists: the tracker enters nothing of a declaration that Lean refuses because its own name, its
//! private form or its user name exists. A `protected` atomic name at the root and a universe
//! name without a use are named gaps since step S4w, part B (module `refused` of
//! `env::context`). It does not port the member checks (a constructor or field name already
//! declared, a field written twice, another member of the same `mutual` block) and enters such
//! declarations whole: open (the README's list, A4 = B-G2, B-G3). A
//! declaration without members whose name is an inherited field is refused by Lean, which
//! holds no constant of that name; the port holds one (reviewer B's `q2/Q2C.out`). That has a
//! consequence in a tree: the port's stopping resolution takes the constant where Lean's goes
//! on to a later stage (probe R1 case B of the check of the fifth run; fixture
//! `pl_gen_touchref`). Since the sixth run rule (f)'s touched set and the parents of a
//! structure do not conclude from such a hit; every other resolving site still does, as in the
//! landed step S4t (the README's list of routes that exist today). **Found in the sixth run,
//! settled by real Lean and repaired there (point 3):** the refusal of a second declaration
//! was concluded from a constant of the file, which Lean may have refused; then Lean accepts
//! the second declaration and holds its members, and the port, holding the first one's kind
//! and none of the second's members, showed `X.Glob` free where Lean refuses it
//! (`pl_gen_redecl`). The landed step entered the second declaration whole (it has the
//! mirror route, `pl_gen_refstruct`: Lean refuses the second `structure Foo`, which has no
//! field `Foo.y`). The text does not tell the two files apart, so since the sixth run a
//! second declaration of a name the FILE declared (since the seventh run: or a module read
//! from its text) is the named gap
//! ([`DoubtRule::Redeclared`], recorded by `ContextTracker::refused_as_declared` and by
//! `command::pdef::decl::check_not_already_declared`; planted
//! `FrontendFault::RedeclaredUnchecked`), and Lean's refusal is concluded only where an
//! module of the toolchain declares the name (certain: shipped data; `pl_gen_redeclimp`).
//! The gap costs nothing on a file Lean accepts: such a file declares no name twice, and
//! the tracker asks once per declaration of a leaf command, before the name enters. Only a
//! name the port read is asked: the handler of definitions reads the name of `def $x := 1`
//! inside a macro's expansion as the anonymous name (an identifier in the place of the
//! `declId` node; the landed step reads it so too), and a hit on the anonymous name is
//! neither Lean's refusal nor the gap (`tests/fixtures/frontend/files/s2b_c01_cmd_macro`,
//! `two_defs b1 b2`: a valid file whose two definitions meet under that unread name). The
//! fixtures where Lean does refuse the second declaration (`pl_gen_refstruct`,
//! `pl_gen_refinst`, `pl_gen_refwhere`, `pl_gen_refderiv`, `pl_gen_pdef2`, `pl_gen_catquot`,
//! `pl_gen_catquotpriv`) are gaps at that declaration since then. What the port concludes
//! from an accepted
//! declaration, and why a refusal by a name that exists changes none of the rest: the name
//! itself (present in both readings); its namespaces (prefixes of a name that exists);
//! the values the parser-definition path reads (`command::pdef::decl`, under its own
//! `checkNotAlreadyDeclared`); a parser attribute on any other definition (rejected or
//! undecided: no registration in either reading); the written auxiliary names, instance
//! generators and user-code entries of the refused declaration stay recorded (wider than
//! Lean: named gaps, `pl_gen_refwhere`, `pl_gen_refderiv`). A refusal by a name that may have
//! been generated (absent from the set) is not asked at the tracker: the name enters in both
//! readings, its members do not in Lean (not examined further).
//!
//! **A hit on a constant the port holds and Lean refused (sixth run of step S4v, point 3).**
//! The port's set holds constants Lean refused (the presence class), so a conclusion from a
//! HIT is not Lean's when the hit is a constant the port entered from text: of the file being
//! read, or (seventh run; the sixth took every imported constant as certain) of the summary of
//! a module outside the toolchain, which compiles in Lean although `#guard_msgs` swallowed
//! the refusal. Only a constant a toolchain module declares is certain. Every place that calls the stopping
//! resolution or a lookup of its own and concludes from the hit, with the landed step S4t
//! (commit 7c0553b1) beside it:
//!
//! | place | what it concludes from a hit | if the hit is a file constant Lean refused | the landed step |
//! |---|---|---|---|
//! | the tracker's `note_touched_constants` (rule (f)) | the constant a declaring attribute or command names | (fifth run) the names Lean reaches behind it were not touched | had the narrower set of `p ++ id`, `N ++ id` without the route's premise (every lowercase name below a constant of the file in doubt): opened by this step, **repaired in the sixth run** (`pl_gen_touchref`, `pl_gen_touchreftwice`, `pl_gen_touchrefexport`) |
//! | the tracker's `structure_record` (third run) | the parent whose fields are flattened | the fields of the wrong parent, an inherited field of Lean's parent shown free | no records: opened by this step, **repaired in the sixth run** (`pl_gen_parentref`, `pl_gen_parentrefopen`, `pl_gen_parentown`) |
//! | the tracker's `refused_as_declared` (second run) | Lean refuses the declaration: nothing of it enters | Lean accepts the second declaration and holds its members; the port showed them free (`X.Glob`) | entered the second declaration whole (the mirror route): opened by this step, settled by real Lean, **repaired in the sixth run**: the refusal only where a toolchain module declares the name, the named gap ([`DoubtRule::Redeclared`]) where the file or a module read from its text does (`pl_gen_redecl`, control `pl_gen_redeclimp`) |
//! | `command::pdef::decl::check_not_already_declared` (first run: parser definitions; fourth run: called by `command::category` for `c.quot` and `Lean.Parser.Category.c`, and for the other forms of the name of Batteries' `alias`) | Lean refuses the definition: the old value stays, nothing registers | Lean accepts it: its value is the parser, the quotation parser registers | no such check for parser definitions and categories (their definitions always entered: the mirror route); the alias refused after a bare `contains` (the same route for the public name): opened by this step for parser definitions and categories, settled by real Lean, **repaired in the sixth run** the same way (`pl_gen_redeclpfield`: `p` is the second value; `pl_gen_redeclcat`: the quotation parser registers); the alias site the same (the other form of the name was this step's own test; the tracker names the gap at every second declaration by `alias`: `u_gen_priv`, `u_gen_privrev` of `tests/frontend_batteries_alias_lean.rs`) |
//! | `command::syntax_cmd` (`syntax (name := …)`, abbreviations) | `has already been declared`: nothing registers | Lean registers the syntax | the same test: a route of the landed step (B-G1's input) |
//! | `command::names` (`has_decl`: the generated kind name, `mkUnusedBaseName`) | the name is taken: the next index | Lean takes the lower index: another kind name in the tree | the same loop: a route of the landed step |
//! | `env::context::open` (`resolve_id` of `open N (x)`, `hiding`, `renaming`, `export`) | the explicit open declaration, the alias | Lean reports an unknown constant and adds none, or its fallback finds another | the same resolution: a route of the landed step for the port's own tables; what the step itself reads from them holds every entry Lean can have (seventh run, section 4) |
//! | the parser name of a syntax item (`StateEnv::resolve_parser_name` over `NotingDecls`) | the parser, category or alias the identifier names | Lean goes on to a later candidate or to `unknown parser` | the same resolution: a route of the landed step |
//! | the class tables (`frontend::driver::plain_checks`, steps S4p, S4q) | a head names a class, or does not | another constant in Lean | the same: a route of the landed step |
//! | the terms of macros and parser definitions, attribute and initializer targets, the toolchain macro forms (`command::macro_eval`, `command::pdef::elab`, `frontend::driver::effects`, `frontend::toolchain_macros`) | the constant an identifier names | another constant, or none | the same calls (their number per file is unchanged since 7c0553b1): routes of the landed step |
//! | every namespace test (`resolve_ns_core`, `is_namespace`) | the namespace exists | Lean reports it unknown, or resolves another | the same: a route of the landed step |
//!
//! The rows marked as routes of the landed step are in the README's list with their smallest
//! inputs. The repair of the rows this step had opened is the rule of the sixth run as the
//! seventh corrected it: no known state rests on a hit that is a constant entered from text (a
//! named gap, or the wide rule of the landed step), and a hit on a constant of the toolchain
//! is Lean's where the text names it without an open declaration or an alias (section 4).
//!
//! **Rule (a) per kind of constant (third run of step S4v, item 1; real Lean: `pl_gen_defkind`,
//! `pl_gen_indkind`, `pl_gen_instkind`, `pl_gen_defpname`, `pl_gen_defkindimp`).** The tracker
//! records the kind of the constant each declaration command makes ([`DeclKind`], from the
//! command's syntax kind; [`GeneratedDoubt::note_kind`]; the constant's own name, not its
//! members, not a declaration Lean refuses, not a constant of another command; the
//! declarations of a `mutual` block enter one by one, in the namespace of the BLOCK
//! (`env::context`'s module `mutual`, eighth run), so each has the kind of its own command, and
//! Lean generates below them the names of the same lists: real Lean,
//! `pl_gen_mutualkind`), and module summaries carry it (`decl_kinds`, format 19; an import without the
//! record: no kind known). On rule (a)'s pass over the declared constants a lowercase
//! component right below a constant with a kind is in doubt only when it is on the list of the
//! kind or a written auxiliary name: the crate-private `definition_component_generated` for
//! `def`, `theorem`, `abbrev`, `opaque`, `axiom` and a named `instance`;
//! `inductive_component_generated` for
//! `inductive` and `class inductive`; a structure keeps entry 4's rule (the closed list
//! without parents; with parents the closed list and the fields the parents bring where the
//! port has the structure's record, every component otherwise). Each list is derived from the generators'
//! source (the places at the two functions) and tested by real Lean on the port's own inputs;
//! rule (f)'s pass never asks a list. Planted `FrontendFault::DefinitionListEmpty`,
//! `InductiveListEmpty`. What the lists depend on of the constant's text is asked beside them
//! and unchanged: the written `where` / `let rec` names and computed fields (the written
//! auxiliary names), the instance names of a `deriving` clause (rule (b), in the current
//! namespace), the `_iff` sibling of an `@[ext]` theorem (rule (d)).
//! A declaration whose OWN name is possibly generated (rules (a) to (d) and (f), asked before
//! the name enters: `FileDecls::generated_constant_in_doubt`) gets no kind: Lean may have
//! refused it (`checkNotAlreadyDeclared`) and hold the generator's constant instead, of a kind
//! the port does not know. Real Lean (fixture `pl_gen_refkind`): after the inductive predicate
//! `Ev`, `theorem Ev.below` is "already declared" and `Ev.below.rec` exists, which the list of a
//! definition would have called free.
//!
//! **Wider than Lean**: (a) holds for every lowercase or `_` component below a constant
//! without a kind (a constructor, a field, a constant of a `coinductive`
//! declaration, of a syntax-declaring command or of a macro, a constant of an import whose
//! summary records no kinds), whereas Lean generates a fixed set of suffixes there (below a
//! constructor `inj`, `injEq`, `sizeOf_spec`, `elim`, `noConfusion`, `Lean/AutoDecl.lean:38`:
//! not ported), and for every component
//! below a structure with parents that has no record (a parent the port cannot place: an
//! abbreviation that unfolds to a structure, a possible local variable, an overloaded or possibly
//! generated name, a parent type that is no application of an identifier, a structure made
//! by a macro; fixture `pl_gen_parentsabbr`; a structure of a `mutual` block has its record,
//! `pl_gen_mutualstruct`), and (b) holds for every
//! `inst…` name of a namespace whatever type the instance has. The cost in rows is measured by
//! the full runs (`README.md`). Entering the names Lean's rule computes from the text alone
//! (`mkInstName` for a type of the file, `T.ofNat`, the recursors and their kin) is not done:
//! the doubt stands for them (a gap, never a known state).
//!
//! # 4. The table of reads (step S4v, seventh and eighth run)
//!
//! **The rule of the step** (eighth run). A conclusion the step introduced
//! 1. holds for every subset of the DOUBTFUL constants (whichever of them Lean holds),
//! 2. is drawn in the CONTEXT Lean has at that place: the current namespace of the command form
//!    (an element of a `mutual` block is elaborated in the namespace of the block, any other
//!    namespaced declaration inside its own), and the local declarations that come before every
//!    constant (the definition or structure itself, the elements of its block, the binders, the
//!    section variables, the fields of earlier parents),
//! 3. reads no derived state (kind, record, closed list) of a name whose meaning may have
//!    changed: a name that entered twice has none, and
//! 4. reads the TEXT of a declaration only where Lean elaborates that text: not where a macro
//!    from outside the toolchain is used in it, or a rule from outside may be in force, of the
//!    file, of an import, or added by the same command (the check of the eighth run); and it
//!    takes a definition's name for the name its parts are made below only where no
//!    `with_decl_name%` sets another. The text a declaration elaborates need not stand in it:
//!    the tactic of an `autoParam` is stored by one declaration and elaborated in every other
//!    that uses the parameter (the second check of the eighth run).
//!
//! Where the code cannot show all four, it takes the wide rule (a named gap). A
//! constant is CERTAIN only when a module of the toolchain declares it (shipped data written
//! from Lean's own environment, `FileDecls::is_certain`); every constant entered from text, of
//! the file and of the summary of a module outside the toolchain, is doubtful: Lean may have
//! refused its declaration, also in a module that compiles (`#guard_msgs in` swallows the
//! refusal). So each READ of port state on the way to a conclusion needs an argument for both
//! readings of what it finds, or it must be WIDE: what it answers can only add a named gap.
//! The table has one row per read. It is made by this command (run in the crate's directory).
//! The test `the_table_of_reads_names_every_reader` of `tests/generated_table_of_reads.rs`
//! looks for the same accessors and fields, by function, and fails when a function that reads
//! one is neither named here nor on the test's own list of functions that conclude nothing
//! (writers, whole-set enumerations, planted faults, each with its reason):
//!
//! ```text
//! grep -nE '(cone|is_below_set_name|every_name_in_doubt|user_name_in_doubt|pair_above|lasting_pair|release|is_absorbed|namespace_possible|set_name_above|touched_here|holder|alias_keys|rewrites|refused_block|rewritten_holds|below_set_name|below_variable_let_rec|let_rec_of_any_name|stored_tactic|curr_namespace|parent_local|mutual_block|is_declared|known_structure|contains|contains_decl|contains_new_name|contains_imported|contains_const|is_certain|is_own|is_protected|declarer_of|declaring_module_indices|module_is_text|lower_bound_declarer|generated_constant_in_doubt|resolution_in_doubt|namespace_in_doubt|namespace_is_certain|toolchain_structure|struct_record|kind_of|open_decls|lean_opens|lean_view|aliases|possible_aliases|possible_alias_targets|resolution_asks|resolve_global_name|imported_registrars|contested_names)\(|\.(curr_namespace|variables|mutual|entered_again|consts|namespaces|structs|kinds|touched|extending|parentless|parentless_extra|written_aux|inst_namespaces|imported_[a-z]+|lower_bound|possible_opens|rewritten|variable_let_recs)\b' \
//!   src/env/generated.rs src/env/generated/{records,absorbed,scoped}.rs src/env/{decls,names,structure_parents}.rs \
//!   src/env/context/{mod,decls,record,structs,open,possible,mutual,joined,locals}.rs \
//!   src/frontend/{export,layered}.rs src/command/pdef/decl.rs
//! ```
//!
//! `frontend::header`, which reads the summaries, is one long function; its row is made by
//! hand from the uses of `source.summary` there and pinned by the same test (a summary field
//! it reads for the predicate must be named in the table).
//!
//! Sources: T = toolchain data (certain); P = presence of a constant or namespace entered from
//! text (doubtful); R = a table built by a resolution that branches on P; X = the command's own
//! text; C = the context the tracker keeps (scopes, variables, the `mutual` block). "Holds" and
//! "lacks" speak of Lean.
//!
//! | reader | what is read | source | both readings, or WIDE |
//! |---|---|---|---|
//! | `is_certain`, `declaring_module_indices`, `module_is_text`, `toolchain_structure` | the modules of the import index that declare the constant, the flag "not the toolchain's own data" per module (`ModuleSource::is_toolchain_module`) | T | The flag is false only for a module whose data the crate ships. A summary from any other source, one for a module only the toolchain's import graph knows included (eighth run, finding B-F2; planted `FrontendFault::GraphModulesCertain`), (written from text by the port, or taken from Lean's own dump) counts as text: doubtful, the wide side. |
//! | `lower_bound_declarer` (rules (a), (c), (d), the declarer of a text) | the constants of the file, the flags | P | WIDE: it starts a rule, and a rule only adds a gap. If Lean lacks the constant, the gap below it stands where Lean registers. |
//! | `record_absent`, `generated_constant_in_doubt`, `template_name_in_doubt`, `namespace_in_doubt`, `resolution_in_doubt` | `contains` as `is_constant` for rule (f)'s fallback and for the level test of `possibly_generated_core` | P, T | The fallback is WIDE (every constant touched). The level test: next row but two. A name ABSENT from the set that Lean holds was generated: below a constant of the set (rule (a) at the shallower level), beside one (rule (d), `foo_ext_iff`) or in a namespace (rules (b), (c)); each rule is asked for the name itself. |
//! | `possibly_generated_rule_at`, `possibly_generated_core` | which levels rule (a) leaves out | T | A level is left out only below a certain name: Lean's constant of that name is the toolchain's and no generator's. Before the seventh run a doubtful name left its level out too: behind a refused `structure Q.below` the generated `Q.below` was not seen (`pl_gen_belowbase`; planted `FrontendFault::DoubtfulLevelSkipped`). |
//! | `possibly_generated_core` (`is_held`) | whether the level's name is held at all | P | It drops the extending clause for a name DEEPER than an inherited field `S.X`. If Lean holds `S.X` as a field it is no constant and nothing is generated below it (finding B-F8); if it is a constant, the level `S.X` itself answers. |
//! | `possibly_generated_core` (rule (b)) | `inst_namespaces`, `imported_inst` | X, C | WIDE over the declarations: every written instance, refused ones included; a module without the record: every namespace. The namespace itself is the context's (row of `curr_namespace`): in a `mutual` block it was the element's own before the eighth run (`pl_gen_mutderiv`, finding A-N1). |
//! | `component_possibly_generated`, `written_aux_holds` | `written_aux`, `imported_aux` | X | WIDE for what the text writes: the written names of every declaration, refused ones included; a module without the record: every component. A `let rec` a macro makes is NOT written there: the row of `rewritten_holds`. |
//! | `component_possibly_generated`, `rewritten_holds` | `rewritten`, `imported_rewritten` (made by `text_rewritten`, `note_rewritten`) | X | WIDE: below a definition whose text Lean need not elaborate as written every component is in doubt, uppercase ones and namespaces included (`pl_gen_rwletrec`, `pl_gen_rwletrecup`, `pl_gen_rwns`, `pl_gen_rwtactic`, `pl_gen_rwletrecimp`, `pl_gen_rwbodyimp`; planted `FrontendFault::RewrittenTextRead`). A module without the record: every constant. |
//! | `text_rewritten`, `rewrites` (`frontend`'s `Expansions`) | the rules of the file before the command, those of the imports whatever their scope, the kinds registered outside the toolchain, whether an earlier part of the command may have added a rule | C, X | The macro rules in force are context. `None` is claimed for a declaration only when no such rule can be in force on a toolchain kind and (for a definition) no node of the text is of a kind from outside; every other answer is WIDE. The toolchain's own macros carry only the `let rec` the text writes. `None` speaks of the text of the declaration alone: a tactic it runs for an `autoParam` stands in another declaration (row of `stored_tactic`; `pl_gen_autopar`). For parents a rule on a tactic kind does not count: no tactic chooses the head of a term (`pl_gen_rwparent`, `pl_gen_rwproj`, `pl_gen_rwpriv`, `pl_gen_rwdecl`, `pl_gen_rwsame`). |
//! | `below_variable_let_rec`, `note_variable_let_recs`, `let_rec_of_any_name` | `variable_let_recs`, `imported_variable_let_recs`, `rewrites` | X, C | WIDE: the `let rec` names written in the binders of a `variable` command and in every quotation (`pl_gen_varletrec`, `pl_gen_varhyg`, `pl_gen_varhygimp`). A quotation that takes the name from an antiquotation records the anonymous name; at every command below a `variable` command whose binders a macro can rewrite there (each definition elaborates them again) while that mark holds, every name is in doubt (`pl_gen_varcode`, `pl_gen_varhyg2`, `pl_gen_varrecimp`, `pl_gen_varlate`, `pl_gen_varlateimp`; planted `FrontendFault::VariableLetRecsDropped`). Without the mark no macro can name a `let rec`: each such node comes from a text (the command's or a quotation's) or from code, which is user code in force. For a namespace also the prefixes of a recorded name (`pl_gen_varletrecns`). The `x_iff` of a recorded `let rec x` with an attribute is recorded beside it, here and among the written names (`let_rec_iff`; `pl_gen_letrecext`; planted `FrontendFault::LetRecIffFree`). Rule R1 (step S4w) is asked here too and reads none of this state: a first component of the shape of a root auxiliary (`lists::root_auxiliary`) is in doubt in every file (`pl_gen_rootaux_*`, `pl_gen_varmatch`; planted `FrontendFault::{RootAuxOnlyMatch, RootAuxOneIndex, RootAuxOff}`). |
//! | `stored_tactic`, `stored_tactic_of`, `hands_over` | `binderTactic` nodes of the file, `stored_tactics` of the imports | X | WIDE: once a tactic is stored (an `autoParam`, a structure field; `Lean/Elab/App.lean:827-854`, `Lean/Elab/StructInst.lean:1137`), every recorded `let rec` name is in doubt below every name, and with the mark every name is: the declaration that uses the parameter is not looked for (`pl_gen_autopar`, `pl_gen_autoparup`, `pl_gen_autoparimp`, `pl_gen_autofield`, `pl_gen_autovar`, `pl_gen_autorec`). A template that stores one can take its text from the use: then the `let rec` names of every rewritten text are recorded too (`pl_gen_autotempl`). `with_decl_name% ?N` there: every name (`pl_gen_autodecl`). A module without the record: a template is taken as known. Planted `FrontendFault::StoredTacticsIgnored`. `autoParam` written as an identifier is user code in force (rule E; `pl_gen_autodef`). |
//! | `below_set_name`, `set_name_above`, `note_declaration_name_terms` | `rewritten`, `imported_rewritten` | X, C | WIDE: `with_decl_name% N e` makes the constants of `e` below `N`, a constant or not, so every name below a recorded name is in doubt whoever declares it, and `N` itself as a namespace (`pl_gen_declname`, `pl_gen_declnamens`, `pl_gen_declnameimp`); in a quotation or a command that is no declaration the use gives `N`: the anonymous name is recorded and every name is in doubt (`pl_gen_declnamemac`, `pl_gen_declnamenot`; planted `FrontendFault::DeclNameTermIgnored`), passed on by the summary of every importer (`rewritten_names`; `pl_gen_declnamepriv`). A node that a macro's code builds without a quotation is user code in force from the macro on (rule E; `pl_gen_codenode`). The namespace of `?N`: the current one and each a namespaced declaration opens. |
//! | `component_possibly_generated`, `parentless_closed_list` | `extending`, `imported_extending` | X, P | WIDE where the set holds the name (every component in doubt). Where it does not, the constant is no structure with written parents in any declaration the port entered; one it did not enter is the named gap `Redeclared`, or refused for certain. |
//! | `kind_of`, `kind_list` | `kinds`, `imported_kinds` | P | If Lean holds THIS declaration, its generators are the kind's list. If it refused it, Lean holds nothing of the name, or the constant of a generator (the shallower level answers, row "levels"), or another declaration: of the file (the gap `Redeclared`, no state after it is claimed), of another module (`contested_names`: the kind is removed). No kind: WIDE. |
//! | `parentless_closed_list` | `parentless`, `parentless_extra`, `imported_parentless` | P | The row before, and the kind must be known as `structure`: a contested or unknown kind keeps the wide rule (`pl_gen_sumtwice`; planted `FrontendFault::ContestedNamesKept`). The sets are kept by user name; a private and a public constant of one user name in one file is the gap `Redeclared`. |
//! | `struct_record`, `inherited_closed_list` | `structs`, `imported_structs`, `parentless_extra` | R (made by `structure_record`) | If Lean holds the structure, its parents are the record's (the rows of `structure_record`, `parent_local` and `text_rewritten`, corrected in the eighth run). If it does not, no name below it exists and the record only adds doubt. Contested names have no record. |
//! | `frontend::header` (the summaries of the modules outside the toolchain) | `instance_namespaces`, `aux_names`, `extending`, `touched`, `touched_patterns`, `parentless` / `parentless_extra`, `decl_kinds`, `decl_structs`, `rewritten`, `variable_let_recs`, `stored_tactics` | P, R, X (as each was recorded) | A module without a field makes the whole import side "not recorded": every instance namespace, every written component, every structure extending, every constant touched, no closed list, no kind, no record, every constant rewritten, every name a `let rec`, a template with a stored tactic: WIDE. The first five sets and the last two are united, and more entries only add doubt, `parentless` excepted, which needs the known kind as well. One name with two different kinds or records has none, and a contested name has none (next row). `possible_exports` goes to the alias table (row of `lean_view`). |
//! | `contested_names` (called by `frontend::header`) | two loaded modules, one read from text, that declare one name | P | WIDE: it removes the kind and the record. |
//! | `touched_by`, `touched_here`, `holder` | `touched`, `imported_touched`, `touched_patterns`, `imported_touched_patterns`, `is_constant` in the fallback | X, R (made by `note_touched_constants`) | WIDE where the set holds the name. Where it does not, no attribute of the text can name the constant: the row of `note_touched_constants`. |
//! | `scoped_rule_at`, `plain_parent_asked`, `below_a_generated_parent`, `in_view`, `set_in`, `set_with`, `pattern_holder`, `of`, `are_of` (module `scoped`, rule R-10 of step S4w, package 10) | for a name with macro scopes: every record of this table as the world of the view reads it, `declared` and `is_constant` for the names of the view, `declared` also for a parent without scopes above a written auxiliary component | X, P, T | Nothing is concluded from a record here: the landed question is asked about the name without its scopes, and each of its rows above answers for the records of the view. A record whose recorder erases the scopes keeps its entries without scopes (`rewritten`, `variable_let_recs`, `touched`, the patterns): WIDE. A record an import lacks stays lacking: WIDE. Real Lean: `k23_macro`, `v2_macro_two_commands`, `p10_*` (`tests/frontend_scoped_generated_lean.rs`; planted `FrontendFault::ScopedNames`). The namespace question, rule (e), rule (g) and rule R1 are not asked: exactly no (module `scoped`). |
//! | `note_joined_scoped_names`, `let_rec_of_a_template`, `uses_syntax_of_a_macro` (module `joined` of `env::context`, clause W6 of rule R-10) | `stored_tactic`, `variable_let_recs`, `imported_variable_let_recs`; `is_declared`, `is_certain` of a syntax kind | X | WIDE: the answers can only add the named gap [`DoubtRule::JoinedScopes`] of a command in whose text a declared name, a `where` or a `let rec` has macro scopes; a syntax kind of a macro that the port does not hold as declared is taken for one all the same unless it has one component; an import that records none counts as one with a `let rec`. That no `let rec` is recorded says that no template, stored tactic or `variable` command gives one (row of `below_variable_let_rec`), so none stands below the name that the text does not show. Whether two names are joined is no read: `Name::joined` (`c10_anon_*`, `p10_w6_*`; planted `ScopedFault::Join*`). |
//! | `reserved_doubt` | `contains` of the prefix | P, T | If the prefix is held: the doubt (WIDE). If the port lacks it, the prefix may be a constant all the same: generated (then rules (a) to (d) and (f) are asked for the prefix, `pl_gen_reservedbelow`, finding A-N2) or itself a reserved name some proof realized (`pl_gen_reservedreal`; whether Lean sees the realized constant depends on `Elab.async`): in doubt as well. Planted `FrontendFault::ReservedBelowGeneratedFree`. |
//! | `inherited_field_doubt` | the constants of the file, `toolchain_structure` | P, T | The shipped table is Lean's. A toolchain constant the FILE's set holds too was refused for certain when the tracker entered declarations; only the constant of a `syntax (name := C)` or a member of a declaration can enter beside it, without a kind: every lowercase component below it is in rule (a)'s doubt, and no INHERITED field of a shipped structure that is no constant is uppercase (a direct one, as `HasSubset.Subset`, is a constant itself). |
//! | `other_form_doubt` | `contains` of the private or the user form | P | WIDE: a hit is the gap `PrivateForm`; a form that is absent is asked by rules (a) to (f). |
//! | `companion_doubt`, `record_companion` | `contains` of `f.eq_unfold`, `f.eq_def`, `f.eq_1` for a definition `f` and for the functions of its `let rec`; of `f.induct`, `f.mutual_induct` if it may recur (`may_name_itself`: an identifier that a longer constant takes, by `contains`, is not `f`) | P | WIDE: a hit is the gap `EqnCompanion` (step S4w, part B, entry S4w-101), also where Lean refused the companion. One the set lacks stands in Lean only if Lean generated it, and for a definition `f` that stands (the declared name is then no free one), or if an attribute's argument names it (`to_additive f.eq_1`), which only user code does: a file that imports such an attribute is a gap from its header on. Real Lean: `p11_doubt_eq_1_*`; planted `FrontendFault::EqnCompanionUnchecked`. |
//! | `refused_by_text`, `refused`, `uses_universe` (module `refused` of `env::context`) | the text of a declaration, or of the elements of a block; `curr_namespace`; the names of the `universe` commands in force | R | WIDE: a hit is the gap `RefusedHeader` (step S4w, part B, entries S4w-104 to S4w-106): Lean refuses the declaration, or the text does not show that a universe name is used where Lean keeps levels. No hit says nothing: the other refusals are not read (the README's list). Real Lean: `p11_refused_protected_*`, `p11_refused_universe_*`; planted `FrontendFault::RefusedHeaderUnchecked`. |
//! | `refused_as_declared`, `check_not_already_declared` | `contains_decl`, `contains_new_name`, then `is_certain` / `contains_imported` of the constant met | P, then T | Lean's refusal is concluded only from a certain constant. A hit on a doubtful one is the gap `Redeclared`: Lean refused one of the two and the text does not show which (`pl_gen_redecl`, `pl_gen_sumredecl`). No hit: the name is free unless generated (`record_absent`). `is_lower_bound` only says that mode N runs. |
//! | `register_declarations`, `note_written_aux_names` | `generated_constant_in_doubt` of the declared name | P | In doubt: no kind, no record, no closed list (WIDE). Asked when the declaration enters; a generator whose base is declared later is seen by the row "levels" when a name is asked. |
//! | `register_declarations` (the constants of `syntax`, of a syntax abbreviation) | nothing: the constant enters without `refused_as_declared` | X | A name under `_root_` is read as `mkDeclName` reads it (`pl_gen_rootboth`; planted `FrontendFault::SyntaxRootKept`). It brings no kind (WIDE below it), and a kind an earlier declaration of the name noted is forgotten (row of `enter_const`). Whether the command registers is concluded in `command::syntax_cmd` from the presence of the name: a landed consumer of a doubtful constant, NOT covered by this table (the README's list, B-G1). |
//! | `enter_handler_constants` | the constants the handlers of a command declared; `is_own`, `generated_constant_in_doubt` of each | X, P | The constants a syntax command names itself (`termFoo`, `c.quot`): each is a `def` Lean elaborates, so it has a definition's kind unless its own name is in doubt, and registers its namespaces (`pl_gen_catns`, `pl_gen_catnsimp`, `pl_gen_genconst`, `pl_gen_genreserved`; planted `FrontendFault::HandlerConstantsHidden`). One the text named stays as it entered. The parts of one command do not see each other's: the driver asks the name of a later part again and names a gap where the tracker refused something (`pl_gen_gensame`, `pl_gen_macdefs`, `pl_gen_gencat`). |
//! | `lean_opens`, `elab_open` | `open_decls`, `possible_opens` | R | The port's entries and every entry Lean can have (rows of `lean_namespaces`, `each_id_target`). An entry too many (one identifier of `open A B` fails in Lean and nothing is added; an entry whose scope has ended) only adds names. |
//! | `lean_view` (`aliases`), `possible_alias_targets`, `possible_aliases`, `each_alias`, `each_possible_alias`, `possible_alias_sets`, `possible_aliases_for_summary`, `add_possible_alias_set`, `add_possible_alias_list`, `listed_alias_targets`, `new_among` | the aliases of the file and of the loaded modules, port's and possible | R | The same for `export`; the summary carries the possible ones (`possible_exports`), so an importer reads them too. An alias of a toolchain module is Lean's own data. |
//! | `lean_namespaces`, `namespace_is_certain`, `imported_registrars` | the registered namespaces and their modules, `namespace_in_doubt` | P, T | Lean stops at the first namespace it holds; the port keeps every held or doubtful one up to the first registered by a toolchain module. Only the public form is asked (finding A2, the README's list). |
//! | `cone`, `touched_pattern_list`, `each_rule_name`, `is_below_set_name`, `every_name_in_doubt`, `user_name_in_doubt`, `pair_above`, `lasting_pair` (module `cones`) | what `namespace_in_doubt` and `resolution_in_doubt` read | X | No new conclusion: whether a rule that holds a name in doubt holds EVERY name below it in doubt, to the end of the file (step S4w; the lemma of each rule in the module's documentation; planted `TrackerFault::EveryPairLasts`). Where it is not shown to last the answer is `Unsettled` and the entries stay a list. |
//! | `namespace_possible`, `step`, `turn`, `advance`, `release` (`env::context`, module `possible`) | the registered namespaces, `is_absorbed`, `cone`, `is_below_set_name`, `namespace_in_doubt`; `possible_opens` | P, X, R | The question of `lean_namespaces` for one name. `is_absorbed` answers first and says what `namespace_in_doubt` would: the same list in the same order, kept as roots and steps (ninth run and step S4w; compared with the list by `every_reader_answers_as_the_list_did` and its forms with numbers and below doubtful names). |
//! | `explicit`, `targets`, `results`, `computed`, `sets`, `keep_the_ports` (a deferred `open N (x)`: `env::context`, module `deferred`) and `new`, `tables`, `state` (the moment kept for it and for an `export`: module `moment`) | the tables of the moment before the command | P, R | The rows of `lean_namespaces` and `each_id_target`, asked later over copies of the same tables; the targets of an identifier are a list, or a set of the same names where the rules of lengths of `Tables::targets` take the set (step S4w; the lemma in the module's documentation; planted `TrackerFault::OpenSetKeepsThePorts`, `OpenSetRestDropped`, `OpenSetsNotFollowed`). |
//! | `narrower`, `walk`, `begin`, `first_shown`, `within`, `held_with_macro_scopes`, `before_name`, `interest` (`env::context`, module `possible::narrowed`) | `possible_opens`; `known_constants`, `alias_keys`, `with_macro_scopes` | R, P | No new conclusion: the entries a reader reads, in the list's order, without those that cannot answer it (step S4w; the lemmas in the module's documentation; planted `TrackerFault::LateShownForgotten`, `ScopedHeldForgotten`). |
//! | `lean_tables`, `alias_keys`, `asked` (a pattern of touched names) | the alias tables of `lean_view`, `possible_opens` | R | WIDE: the row of `note_touched_constants`; a pattern stands for the names the enumeration would list. |
//! | `each_id_target` | `is_certain (N ++ x)`; else `resolution_asks`, `contains`, `resolution_in_doubt` | T; P, R | Certain: Lean answers `N.x`. Else `N.x` and every name the fallback can ask that is held or in doubt; ambiguity and failure in Lean give no entry, which the wider list covers. |
//! | `lean_open_decls`, `lean_export_aliases` | `possible_opens`, the scope's `open_decls` | R | The rows above, each later identifier over the possible entries of the earlier ones. |
//! | `possible_export`, `each_target`, `each_namespace`, `each_id_target`, `each`, `target_set` with `other_namespaces`, `possible`, `possible_by_components`, `nameless`, `is_settled`, `every_name_below` (`every_name_below_in_doubt`), `all_below`, `still_in_doubt`, `is_above_a_known_name`, `at_or_below`, `part`, `entry`, `quiet`, `all_behind`, `behind_entries`, `followed` (`env::context`, module `targets`) | the rows of `lean_namespaces` and `each_id_target`; `cone`, `known_constants`, `each_rule_name`, `begins_a_touched_name`, `let_recs_below_any_name`, `private_modules`, `lean_view_listed`, `possible_alias_sets` | P, T, X, R | No new conclusion: the targets of `lean_export_aliases`, listed, or as a set of the same names where the rules of lengths of `Tables::targets` take the set (step S4w; the lemma in the module's documentation; what an earlier set rests on is asked again, `still_in_doubt`; planted `TrackerFault::TargetsRestNotAsked`; planted `TrackerFault::TargetsHidingIgnored`, `TargetsStepHidingIgnored`, `TargetsPrivateDropped`). |
//! | `note_touched_constants` | `resolution_asks` over `lean_view` and `lean_opens`; `open_decls` | R, X | WIDE: every name any stage of Lean's resolution can ask is touched, no presence is tested, `protected` is not read (`pl_gen_touchref`, `pl_gen_tblopen`, `pl_gen_tblexport`). |
//! | `structure_record` | `resolve_global_name` over the port's set, `open_decls`, its aliases | R, P | The port's hit is only a candidate: a name passed over that is in doubt withholds the record, and the rows of `parent_local` and `other_parent_candidate` must exclude every other candidate. |
//! | `other_parent_candidate` | `is_certain`, `is_protected`, `resolution_asks` over both tables, `contains`, `resolution_in_doubt` | T, P, R, C | The current namespace is the context's (row of `curr_namespace`), and no local answers (row of `parent_local`). A certain hit the TEXT names: Lean stops there unless a name only its tables ask, or a doubtful constant, comes first: then no record. Any other hit: Lean takes it or finds nothing, because no other name it can ask is held or in doubt; in the second case Lean refuses the structure and the record only adds doubt (`pl_gen_tblnscert`, `pl_gen_tblalias`, `pl_gen_tblparent`; planted `FrontendFault::CertainHitTrusted`). The `protected` flag of a text is no fact of Lean's: a doubtful constant passed over for it is a rival (`pl_gen_sumprot`; planted `FrontendFault::ProtectedFlagTrusted`); the flag of a certain constant is the toolchain's (its modules come first in the index), and a name the file's set holds too has no shipped record. |
//! | `structure_record` (`lookup`) | `struct_record`, else `toolchain_structure` | R, T | The rows above, for the parent; no record: none for the child (WIDE). |
//! | `enter_const`, `is_declared` | the constants of the file and of every loaded module, as far as the module's view shows them (`declaring_module_indices`; every name of a text module that is not private) | P | WIDE: the one place a constant of the file enters. Of a name held already one of the two declarations is not Lean's: its kind, its record and with the kind its closed list are forgotten for good, for the file and its importers (`note_entered_again`; `pl_gen_memberlate`, `pl_gen_memberlateimp`; planted `FrontendFault::DerivedStateKept`). An import that declares the name too: the same through `contested_names`. The `touched`, `extending`, written and instance sets only add doubt and stay; `no_record` is text. |
//! | `curr_namespace` of a plain command | the innermost scope | C | Lean's scope stack: `namespace`, `section`, `end` are followed command by command (`elab_command`, `add_scope_with`, `add_scopes_with`), and an `end` Lean refuses is refused (`elab_end`). |
//! | `curr_namespace` of a namespaced declaration (`elab_command`) | the scope `expand_decl_namespace` opens | C | `expandNamespacedDeclaration`, `Lean/Elab/Declaration.lean:150-158`; not for a name under `_root_`. |
//! | `curr_namespace` in a `mutual` block (`elab_mutual`, `elab_leaf`, `mutual_block`, `mutual_elements_agree`, `decl_names`) | the block's scope, the names of its elements | C, X | `Lean/Elab/Declaration.lean:175-289` (the module `mutual` of `env::context`): the longest common prefix of the elements' namespaces, else the current one, whatever the element's own name (`pl_gen_mutns`, `pl_gen_mutcommon`, `pl_gen_mutwhole`, `pl_gen_mutinner`, `pl_gen_mutpdef`; planted `FrontendFault::MutualElementsNamespaced`). An element's name registers the namespaces of its constant alone (`pl_gen_mutunder`; planted `FrontendFault::BlockElementNamespaces`). |
//! | `elab_mutual`, `refused_block` | the kinds of the elements | X | A block of two sorts of elements, with an element that is no declaration, or of preamble commands alone: Lean refuses it and nothing of it is elaborated (`pl_gen_mutrefused`, `pl_gen_mutpreonly`; planted `FrontendFault::RefusedBlockRuns`). An element some macro can still turn into a declaration: the named gap `ElabCommandEffectUnknown`. |
//! | `elab_mutual` (rule R-3d of step S4w part B) | for every ordered pair of elements of a `mutual` block, the declared names of one element (`declared_names`, `full_declared_name` in `curr_namespace`, `mk_private_name` for a private one) against a copy of the shared moment in which the OTHER element alone is registered (`at_leaf`, `register_declarations`): `resolution_in_doubt` and `record_absent` at `AbsentSite::Declaration`; part 3e: BEFORE the pairs each element's full declared name against the tables of the moment (`standing_declaration`: the name, its user form, its private form, CERTAIN where a module of the toolchain declares it), a certain hit making the block a NAMED GAP at its command (part 3f, rule R-3f-1, in place of part 3e's known refusal R-3e-1: `block_not_followed` records the doubt with a sentence of its own, nothing is registered, no handler runs, no error is predicted); behind it, part 3f, rule R-3f-2: the headers of a block of definitions compared by their text (`mutual_headers_refused`: `unsafe`, `noncomputable`, `partial`, `example`, theorem, the written universe names, the combinations one header may not have), a difference the same named gap; in each pair, on the owned copy (`leaf_copy`), also the MEMBERS the text of the asked element declares, and whether the copy HOLDS the name (`record_redeclared`: rule R-3e-2) | (a) to (g), the reserved names, the other forms: the landed question, not narrowed | `Lean/Elab/MutualDef.lean:1195-1448` (the headers of all elements, then the bodies, then `addPreDefinitions`: a matcher `mkAuxName `match` of one body, `Lean/Elab/Match.lean:1159-1162`, is added while no element stands), `Lean/Elab/MutualInductive.lean:1413-1581`. Real Lean: `r3c_mut_match`, `r3d_mut_msg`, `r3d_mut_rev` (both orders: "(kernel) constant has already been declared 'zzff.match_1'"), `r3d_mut_ind` (`zzT.rec`), `r3d_mut_ns`, `r3d_mut_priv`, `r3d_mut_pre`; not narrowed by generator: `r3c_mut_parsers`, `r3c_mut_plain` are gaps where Lean's block stands (a named cost). Planted `FrontendFault::MutualDoubtNotAsked`, `MutualDoubtEarlierOnly`, `MutualDoubtByText`. Part 3e: `Lean/Elab/MutualDef.lean:1210-1211`, `Lean/Elab/MutualInductive.lean:1708-1709` (the name of every element is checked first), `Lean/Elab/DeclModifiers.lean:29-55`. Real Lean: `r3e_refused_tc`, `r3e_refused_tc_rev`, `r3e_refused_three`, `r3e_refused_ns`, `r3e_refused_priv`, `r3e_refused_ind`, `r3f_prot_def`, `r3f_prot_type`, `r3f_prot_ctor`, `r3f_prot_field`, `r3f_m1_earlier` (refused by Lean, which keeps the `protected` marks of the names before the refusing one, `Lean/Elab/DeclModifiers.lean:251-253`: the gap; control `r3f_unprot_ctl`), `r3f_mix_thm`, `r3f_mix_partial`, `r3f_mix_unsafe`, `r3f_mix_example`, `r3f_mix_noncomp`, `r3f_mix_macro`, `r3f_mix_univ` (`Lean/Elab/MutualDef.lean:75-113`: the gap; controls `r3f_ctl_defs`, `r3f_ctl_instance`, `r3f_ctl_abbrev`, `r3f_ctl_partial`, `r3f_ctl_ncsection`), `r3e_refused_earlier`, `r3e_refused_privst` (the landed `Redeclared`), `r3e_holds_ctor`, `r3e_holds_ctor_rev`, `r3e_holds_field`, `r3e_holds_field_rev`, `r3e_member_earlier` (R-3e-2); planted `MutualRefusedElementSkippedOnly`, `MutualHeaderMixNotAsked`, `MutualDoubtConstantsOnly`. Part 3g (rule R-3g-1): `nonrec` in a block of two or more definitions (`mutual_nonrec_refused`; `Lean/Elab/MutualDef.lean:1535-1536`, before any name check: the gap, asked first; real Lean: `r3g_mix_nonrec`, `r3g_nonrec_certain`, control `r3g_ctl_nonrec_one`); planted `MutualNonrecNotAsked`. |
//! | `curr_namespace` after `… in`, `with_weak_namespace`, `scoped[NS]` (`elab_command`, `with_weak_namespace`, `enter_weak_namespace`) | the scope the wrapper sets up | C | `expandInCmd` opens a section and elaborates both commands in it; the weak namespace is Lean's own steps. |
//! | `curr_namespace` of a macro's expansion (`elab_command`) | the scope of the command expanded | C | `elabCommand` on the expansion in the command's place: the rows above for what the expansion is (`pl_gen_mutmacro`). A macro the port does not expand is the driver's gap. |
//! | `parent_local`, `may_bind` | the structure's own local, the elements of its block, `variables`, the binders of the headers, the fields and projections of earlier parents (`known_structure`) | C, X, R | Lean asks the local context first (the module `locals` of `env::context`). The structure itself: the parent is skipped, as Lean does (`pl_gen_selfparent`, `pl_gen_selfprot`). Any other local that can match at any prefix of the identifier: no record (WIDE; `pl_gen_parentbinder`, `pl_gen_parentvar`, `pl_gen_parentfield`; planted `FrontendFault::ParentLocalsIgnored`). Binders of a `variable` command a macro can rewrite (`HeaderNames::hidden`, set by `note_variable_let_recs`) can bind a name the text does not show: they match anything (WIDE; `pl_gen_parentautovar`); a macro in the structure's own header: the row of `text_rewritten` (`pl_gen_parentauto`). Variables an elaborator outside the toolchain adds are the driver's gap. |
//! | `classify_definition` | the locals of the definition and of its `mutual` block | C, X | WIDE: a body that can name one of them is not evaluated, but a constant the environment has under a longer part of the name goes first, as in Lean (`pl_gen_mutpsib`, `pl_gen_selfpdef`; `p11_longer_body`, step S4w, part B; a macro function's body is never evaluated: `pl_gen_selfmacro`; planted `FrontendFault::PdefLocalsIgnored`). Only where it is ONE constant (`p11_doubt_two_heads`). For every identifier of a definition with a value the absent names asked before the constant found are recorded (`AbsentSite::ParserName`; entries S4w-100 and S4w-102): one Lean may have generated is the nearer one (`p11_doubt_cases_on`, `p11_doubt_cases_on_other`, `p11_doubt_cases_on_number`). A fault of the landed state, repaired in the eighth run. |
//! | `resolution_candidates`, `resolve_private`, `resolve_qualified`, `resolve_exact`, `resolve_open_decls` (`env::names`) | the sets and tables the caller passes | P, R | No conclusion of their own: the parts of `resolve_global_name` and `resolution_asks`, under the rows of their callers. |
//! | `elab_export` | `curr_namespace`, the port's aliases | C, R | The row of `lean_export_aliases`. |
//! | `of_run` (`frontend::export`) | every set above, for the summary | P, X, R | Written as recorded, the kinds and records of names that entered twice left out; the importer reads them under the row of `frontend::header`. |
//! | `contains`, `contains_const`, `contains_decl`, `visible`, `is_protected`, `aliases`, `private_candidates`, `declaring_modules` (`env::decls`) | the sets themselves | P, T | No conclusion: they are the accessors the rows above read. |
//! | `resolve_ns_core`, `resolve_id`, `resolve_name_using_namespaces_core`, `elab_open_decl`, `elab_export_in` | the port's own `open` and `export` (which namespaces are activated, which entries the scope gets) | P | NOT covered: consumers of the landed step (the README's list of routes). The step's own readers use the possible entries instead. |
//!
//! What the table does not say: the landed consumers of a doubtful constant (`command::
//! syntax_cmd`, `command::names`, the parser names, the class tables, macro code) conclude from
//! presence as before; each is in the README's list with its smallest input. The seventh
//! run closed the table with "no row was found that is neither argued nor wide"; the check of that
//! run found the rows missing that speak of the context and of a name entering twice, and the first
//! check of the eighth the rows of the macro rules in force: a search for reads finds no context
//! the code does NOT read. So the sentence is only this: every reader the search finds has a row or a reason in the test.

mod absorbed;
mod cones;
mod lists;
mod records;
mod scoped;
mod targets;

use super::decls;
use super::shared::{SharedMap, SharedSet};
use super::structures::StructureRecord;
use crate::name::{MacroScopesView, Name, NameView};
pub use absorbed::TouchedPattern;
pub(crate) use absorbed::{
    has_number, inside_private_prefix, AbsorbedRoot, AbsorbedSet, EXPANDED_TOUCHED_NAMES,
};
pub(crate) use cones::Cone;
pub(crate) use lists::{
    definition_component_generated, inductive_component_generated, parentless_component_generated,
};
pub use records::StoredTactic;
#[cfg(feature = "instrument-faults")]
pub use scoped::ScopedFault;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
pub use targets::TargetSet;
pub(crate) use targets::{SplitSet, TargetBuilder};

/// The site that concludes from the absence of a name (step S4v, section 2): which question of
/// Lean's the port answers with "absent".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum AbsentSite {
    /// A new declaration name is taken as free (`checkNotAlreadyDeclared`): `syntax (name :=
    /// …)` and the forms that expand to it, syntax abbreviations.
    DeclName,
    /// A namespace test (`open`, `export`, `open … in`).
    Namespace,
    /// An identifier of a macro's term antiquotation that resolves to nothing (finding B1 of
    /// the S4b review).
    MacroIdent,
    /// A candidate the resolution of a parser name passes over (`resolveParserNameCore`,
    /// `Lean/Parser/Extension.lean:794-825`; finding B-F1), and one passed over for an identifier
    /// of a definition the evaluator gives a value (`resolveGlobalName`; step S4w, part B, entry
    /// S4w-100).
    ParserName,
    /// A generated kind name taken as the first free one (`mkUnusedBaseName`,
    /// `Lean/Elab/Util.lean:230-241`; findings A-F4, B-F2).
    KindName,
    /// The name of a parser definition taken as free (`checkNotAlreadyDeclared` through
    /// `mkDeclName`, `Lean/Elab/DeclModifiers.lean:29-50`; findings B-F3, A-F7).
    ParserDef,
    /// The identifier of `open N hiding x`, `open N renaming x → y`, `open N (x)`
    /// (`resolveId`, `Lean/Elab/Open.lean:39-44`; finding B-F5).
    OpenId,
    /// The name of Batteries' `alias name := target` of a description constant taken as free
    /// (`mkDeclName` and `checkNotAlreadyDeclared`, `Batteries/Tactic/Alias.lean:190,208`;
    /// step S4v, fourth run: real Lean `batteries_alias/use/u_gen_*.lean`).
    AliasName,
    /// The name of a declaration whose members the tracker enters (its constructors, fields,
    /// projections: `ContextTracker::register_declarations` of `env::context`): Lean refuses
    /// the declaration at `mkDeclName` (`checkNotAlreadyDeclared`,
    /// `Lean/Elab/DeclModifiers.lean:29-55`; `checkIfShadowingStructureField`, `:256-264`)
    /// when the name was generated, is reserved or is an inherited field, and then none of its
    /// members exists (step S4v, fourth run: real Lean `pl_gen_trkfield`, `pl_gen_trkrec`,
    /// `pl_gen_trkreserved`).
    Declaration,
}

/// Which part of the predicate holds (step S4v): the rule of section 3.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum DoubtRule {
    /// Rules (a) to (d): a generator of the file or of a module outside the toolchain.
    Generated,
    /// Rule (e): a reserved name (`isReservedName`, `Lean/ResolveName.lean:69-70`) below a
    /// constant, whose predicate the port cannot evaluate (finding A-F1).
    Reserved,
    /// Rule (f): a name below a constant a declaring attribute or command of the file or of a
    /// module outside the toolchain was applied to (`attribute [ext]`, `deriving instance`;
    /// findings A-F2, A-F5).
    Touched,
    /// Rule (g): a flattened field of a toolchain structure, which Lean refuses as a
    /// declaration name (`checkIfShadowingStructureField`; finding A-F3; since the third run
    /// read from the shipped structure table).
    InheritedField,
    /// The other form of a declaration name (third run of step S4v, third instance):
    /// `checkNotAlreadyDeclared` also refuses a public name whose private form
    /// `mkPrivateName env declName` exists or is reserved, and a private name whose user name
    /// exists (`Lean/Elab/DeclModifiers.lean:44-55`). A hit found by asking that other form
    /// (real Lean: `pl_gen_privconst`, `pl_gen_privgen`, `pl_gen_privmatch`, `pl_gen_privrev`).
    PrivateForm,
    /// A companion of a definition stands (step S4w, part B, entry S4w-101): Lean refuses the
    /// definition `f` where `f.eq_1`, `f.eq_def` or `f.eq_unfold` is a constant
    /// (`ensureEqnReservedNamesAvailable`, `Lean/Meta/Eqns.lean:89-92`), and a recursion where
    /// `f.induct` or `f.mutual_induct` is one. The name itself is free;
    /// real Lean: `p11_doubt_eq_1_unread`, `p11_doubt_eq_1_syntax`, `p11_doubt_eq_1_plain`.
    EqnCompanion,
    /// Lean refuses the declaration, or may, by what its text shows (step S4w, part B, entries
    /// S4w-104 to S4w-106): `protected` outside every namespace, a universe name written twice, already
    /// declared or unused. The port holds the constant, Lean does not;
    /// real Lean: `p11_refused_protected`, `p11_refused_universe`.
    RefusedHeader,
    /// A second declaration of a name the FILE, or (seventh run) a module read from its
    /// text, declared before (sixth run of step S4v, point 3). Lean refuses a declaration whose name exists (`checkNotAlreadyDeclared`,
    /// `Lean/Elab/DeclModifiers.lean:29-55`), but the port holds the first declaration
    /// whether Lean accepted it or refused it (a field written twice, …: the presence
    /// class), so the text does not show which of the two Lean holds:
    /// the named gap. A name a module of the TOOLCHAIN declares is certain (shipped data)
    /// and stays Lean's refusal. Real Lean: `pl_gen_redecl`, `pl_gen_redeclpfield`,
    /// `pl_gen_redeclcat` (the second declaration accepted), `pl_gen_refstruct`,
    /// `pl_gen_pdef2`, `pl_gen_catquot` (the second refused), `pl_gen_redeclimp` (the
    /// control).
    Redeclared,
    /// Clause W6 of rule R-10 (step S4w, package 10): the command declares a constant, or Lean
    /// declares one below it, under a name joined from two names that BOTH have macro scopes.
    /// Lean's `Name.append` gives the anonymous name there (`Init/Prelude.lean:5919-5934`): the
    /// constant is anonymous, what lands below it stands at the root, and a second one is refused
    /// (real Lean: `c10_anon_*`, `p10_w6_*`).
    JoinedScopes,
}

/// One conclusion from absence on a name the predicate calls possibly generated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DoubtHit {
    /// The name (or namespace) in doubt.
    pub name: Name,
    /// `true` for a namespace test.
    pub namespace: bool,
    /// The generator that may have made it (section 1), with the command or module.
    pub generator: String,
    /// The site that concluded from the absence (step S4v).
    pub site: AbsentSite,
    /// The rule that holds (step S4v).
    pub rule: DoubtRule,
}

/// **The kind of a declared constant** (step S4v, third run, item 1): the declaration command
/// that made it, read from the command's syntax kind (`Lean.Parser.Command.declaration` and
/// the kind of its second child, `Lean/Parser/Command.lean`). Rule (a) asks the list of the
/// kind (the crate-private `definition_component_generated` and
/// `inductive_component_generated`) instead of
/// doubting every lowercase component. Recorded for the declaration's own constant only: a
/// constructor, a field, a constant of a syntax-declaring command or of a macro has no kind
/// here and keeps the wide rule (each declaration of a `mutual` block has its own kind).
///
/// ```
/// use oxilean_syntax::env::generated::DeclKind;
/// let kind = DeclKind::of_declaration_kind("Lean.Parser.Command.theorem");
/// assert_eq!(kind, Some(DeclKind::Theorem));
/// assert_eq!(DeclKind::of_declaration_kind("Lean.Parser.Command.mutual"), None);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum DeclKind {
    /// `def` (`Lean.Parser.Command.definition`).
    Definition,
    /// `theorem`.
    Theorem,
    /// `abbrev`.
    Abbrev,
    /// `opaque`.
    Opaque,
    /// `axiom`.
    Axiom,
    /// `instance` with a written name.
    Instance,
    /// `inductive` (`coinductive` is another syntax kind and has no kind here: the wide
    /// rule).
    Inductive,
    /// `class inductive`.
    ClassInductive,
    /// `structure` / `class` (with or without parents: [`GeneratedDoubt::note_parentless`]
    /// and [`GeneratedDoubt::note_extending`] say which).
    Structure,
}

impl DeclKind {
    /// The kind of the declaration whose syntax kind (the second child of
    /// `Lean.Parser.Command.declaration`) is `kind`; `None` for every other command.
    pub fn of_declaration_kind(kind: &str) -> Option<DeclKind> {
        Some(match kind.strip_prefix("Lean.Parser.Command.")? {
            "definition" => DeclKind::Definition,
            "theorem" => DeclKind::Theorem,
            "abbrev" => DeclKind::Abbrev,
            "opaque" => DeclKind::Opaque,
            "axiom" => DeclKind::Axiom,
            "instance" => DeclKind::Instance,
            "inductive" => DeclKind::Inductive,
            "classInductive" => DeclKind::ClassInductive,
            "structure" => DeclKind::Structure,
            _ => return None,
        })
    }

    /// Rule (a)'s list of the kind: can a generator have made the lowercase component `s`
    /// right below a constant of this kind? `None`: the kind has no list of its own here (a
    /// structure: the closed list of entry 4 where it has no parents, every component where
    /// it has).
    fn component_generated(self, s: &str) -> Option<bool> {
        match self {
            DeclKind::Definition
            | DeclKind::Theorem
            | DeclKind::Abbrev
            | DeclKind::Opaque
            | DeclKind::Axiom
            | DeclKind::Instance => Some(definition_component_generated(s)),
            DeclKind::Inductive | DeclKind::ClassInductive => {
                Some(inductive_component_generated(s))
            }
            DeclKind::Structure => None,
        }
    }
}

/// The structures without parents of the lower-bound imports and the conditional members of
/// their closed lists (step S4v, entry 4; `ModuleSummary::parentless`, `parentless_extra`).
type ImportedParentless = (
    Arc<std::collections::BTreeSet<Name>>,
    Arc<std::collections::BTreeSet<Name>>,
);

/// **The predicate "possibly generated"** and the record of its hits (see the
/// [module documentation](self)). Cloning shares the record.
#[derive(Clone, Debug, Default)]
pub struct GeneratedDoubt {
    /// Per module of the import index ([`super::ModuleDecls`] order): its declaration set is a
    /// lower bound (a module outside the toolchain).
    pub(crate) lower_bound: Arc<[bool]>,
    /// The namespaces in which the file ran an instance-name generator, with the first command.
    inst_namespaces: SharedMap<Name, String>,
    /// The namespaces in which the lower-bound modules of the closure ran an instance-name
    /// generator, from their summaries (`ModuleSummary::instance_namespaces`); `None` when one
    /// of them does not record it (then every namespace is in doubt).
    imported_inst: Option<Arc<std::collections::BTreeSet<Name>>>,
    /// The written auxiliary names of the file (rule (a)'s narrowing): every component of the
    /// name of a `where` / `let rec` declaration and of a named parent (`extends h : P`).
    written_aux: SharedSet<String>,
    /// The same names of the lower-bound modules of the closure, from their summaries
    /// (`ModuleSummary::aux_names`); `None` when one of them does not record them (then every
    /// component below one of their constants is in doubt).
    imported_aux: Option<Arc<std::collections::BTreeSet<String>>>,
    /// The structures of the file whose fields Lean flattens from parents (an `extends`
    /// clause, `class abbrev`): an uppercase component right below one can be an inherited
    /// field (`checkIfShadowingStructureField`).
    extending: SharedSet<Name>,
    /// The same structures of the lower-bound modules of the closure, from their summaries
    /// (`ModuleSummary::extending`); `None` when one of them does not record them.
    imported_extending: Option<Arc<std::collections::BTreeSet<Name>>>,
    /// Rule (f) (step S4v): the constants a declaring attribute or command of the file was
    /// applied to (`attribute [ext] C`, `deriving instance … for C`, `gen_injective_theorems%
    /// C`, …), with the command.
    touched: SharedMap<Name, String>,
    /// The same constants of the lower-bound modules of the closure, from their summaries
    /// (`ModuleSummary::touched`, format 17); `None` when one of them does not record them
    /// (then every constant below which a name is tested is in doubt as touched).
    imported_touched: Option<Arc<std::collections::BTreeSet<Name>>>,
    /// Ninth run of step S4v: the names the attributes and commands of rule (f) touch through
    /// open declarations at or below a rewritten definition, as patterns (module `absorbed`).
    touched_patterns: absorbed::PatternIndex,
    /// The same of the lower-bound modules of the closure, from their summaries
    /// (`ModuleSummary::touched_patterns`, format 27; none when `imported_touched` is `None`).
    imported_touched_patterns: Arc<absorbed::PatternIndex>,
    /// Finding B-F9 (step S4v): the command that declared each constant of the file (its
    /// syntax kind), so that a hit below one names it.
    declarers: SharedMap<Name, String>,
    /// Step S4v, entry 4: the structures of the file without parents (user names), below which
    /// rule (a) asks the closed list ([`parentless_component_generated`]).
    parentless: SharedSet<Name>,
    /// The conditional members of the closed list (full user names: `S.ext`, `S.ext_iff` under
    /// `@[ext]`; `S.ofNat`, `S.ofNat_ctorIdx` with a `deriving` clause).
    parentless_extra: SharedSet<Name>,
    /// The same two sets of the lower-bound modules of the closure, from their summaries
    /// (`ModuleSummary::parentless`, `parentless_extra`, format 18); `None` when one of them does
    /// not record them (then no imported structure is known to be without parents: the wide
    /// side).
    imported_parentless: Option<ImportedParentless>,
    /// Third run of step S4v, item 1: the kind of each constant a declaration command of the
    /// file made (the constant's own name, private form included).
    kinds: SharedMap<Name, DeclKind>,
    /// The same of the lower-bound modules of the closure, from their summaries
    /// (`ModuleSummary::decl_kinds`, format 19); `None` when one of them does not record them
    /// (then no imported constant has a known kind: the wide side).
    imported_kinds: Option<Arc<BTreeMap<Name, DeclKind>>>,
    /// Third run of step S4v, item 2: what Lean's structure extension holds for each structure
    /// of the file whose parents the port could follow (the constant's own name, private form
    /// included): its direct fields, subobjects, parents and flattened fields
    /// ([`super::structure_parents::elaborate_structure`]). A structure without a record
    /// keeps the wide rule.
    structs: SharedMap<Name, Arc<StructureRecord>>,
    /// The same of the lower-bound modules of the closure, from their summaries
    /// (`ModuleSummary::decl_structs`, format 20); `None` when one of them does not record
    /// them (then no imported structure has a record: the wide side).
    imported_structs: Option<Arc<BTreeMap<Name, StructureRecord>>>,
    /// Eighth run of step S4v (finding B-F1 of the check of the seventh): the names of the file
    /// that entered although the port held a constant of the name. Neither the kind nor the
    /// record of such a name is known: every reader and both exports leave it out.
    entered_again: SharedSet<Name>,
    /// Eighth run of step S4v (finding A-M2 of its check): the constants of the file (user names)
    /// whose definition a macro or elaborator from outside the toolchain can have rewritten, with
    /// what does. A `let rec` such a macro makes is a constant right below the definition, under a
    /// name the text need not show: every component below one is in doubt. Also the names a
    /// `with_decl_name%` term sets (second fix round), which need not be constants.
    rewritten: SharedMap<Name, String>,
    /// The same constants of the lower-bound modules of the closure, from their summaries
    /// (`ModuleSummary::rewritten`, format 23); `None` when one of them does not record them
    /// (then every component below one of their constants is in doubt).
    imported_rewritten: Option<Arc<std::collections::BTreeSet<Name>>>,
    /// Eighth run of step S4v: the names of the `let rec` declarations in the binders of the
    /// file's `variable` commands, and those its templates write. `variable` elaborates them
    /// below no declaration, and the next definition makes them constants of the ROOT
    /// namespace: such a name, and every name below it, is in doubt (real Lean:
    /// `pl_gen_varletrec`, `pl_gen_varhyg`). The anonymous name says that a template takes the
    /// name from an antiquotation ([`Self::let_rec_of_any_name`]).
    variable_let_recs: SharedSet<Name>,
    /// The same names of the lower-bound modules of the closure
    /// (`ModuleSummary::variable_let_recs`, format 23); `None`: not recorded, then every name is
    /// in doubt.
    imported_variable_let_recs: Option<Arc<std::collections::BTreeSet<Name>>>,
    /// Eighth run of step S4v (findings R2A-2 and R2A-3): what the file stores of tactics that
    /// other declarations elaborate.
    stored: StoredTactic,
    /// The same of the lower-bound modules of the closure (`ModuleSummary::stored_tactics`, format
    /// 26); `None`: not recorded, then a template with one is taken as known.
    imported_stored: Option<StoredTactic>,
    /// Seventh run of step S4v (the clause the sixth left): why a structure of the file with
    /// parents got no record (its own name; the place of `ContextTracker::structure_record`
    /// that gave up, with the parent). Text of the gap's message only: no answer reads it.
    no_record: SharedMap<Name, String>,
    /// Step S4w, package 10: this predicate is the world of a view (`GeneratedDoubt::in_view`,
    /// module `scoped`): its names stand for those with these macro scopes. `None`: the file's.
    view: Option<Arc<MacroScopesView>>,
    /// Step S4w, package 10: the keys with macro scopes of the file's records above, by their
    /// scopes (`note_scoped_key`, called wherever a record gets a key): a question about a name
    /// with scopes does not go over the records.
    scoped_keys: SharedMap<Name, std::collections::BTreeSet<Name>>,
    /// Step S4w, package 10: the imports' names with macro scopes, by their scopes.
    scoped_imports: scoped::ScopedImports,
    /// Planted fault (feature `instrument-faults`, step S4w, package 10): a defect of rule R-10.
    #[cfg(feature = "instrument-faults")]
    pub(crate) fault_scoped: Option<ScopedFault>,
    /// Planted fault (feature `instrument-faults`): the fields and parent projections a
    /// structure gets from its parents are not asked (the conclusion taken with the closed
    /// list of a structure without parents).
    #[cfg(feature = "instrument-faults")]
    pub(crate) fault_inherited_set_dropped: bool,
    /// Planted fault (feature `instrument-faults`): the list below a definition answers "free"
    /// for every component (the conclusion taken without the list).
    #[cfg(feature = "instrument-faults")]
    pub(crate) fault_definition_list_empty: bool,
    /// Planted fault (feature `instrument-faults`): the same for the list below an inductive
    /// type.
    #[cfg(feature = "instrument-faults")]
    pub(crate) fault_inductive_list_empty: bool,
    /// Planted fault (feature `instrument-faults`): the closed list also answers on rule (f)'s
    /// pass (below a constant a declaring attribute or command was applied to).
    #[cfg(feature = "instrument-faults")]
    pub(crate) fault_closed_list_on_touched: bool,
    /// Planted fault (feature `instrument-faults`): what a summary says about a name that two
    /// modules read from text declare is kept (the behaviour before the seventh run).
    #[cfg(feature = "instrument-faults")]
    pub(crate) fault_contested_names_kept: bool,
    /// Planted fault (feature `instrument-faults`): a level whose name the port holds from
    /// text is not asked (the behaviour before the seventh run).
    #[cfg(feature = "instrument-faults")]
    pub(crate) fault_doubtful_level_skipped: bool,
    /// Planted fault (feature `instrument-faults`): the kind and the record of a name stay when
    /// another constant of the name enters (the behaviour before the eighth run).
    #[cfg(feature = "instrument-faults")]
    pub(crate) fault_derived_state_kept: bool,
    /// Planted fault (feature `instrument-faults`): a reserved shape is asked for only below a
    /// constant the port holds (the behaviour before the eighth run).
    #[cfg(feature = "instrument-faults")]
    pub(crate) fault_reserved_below_generated_free: bool,
    /// Planted fault (feature `instrument-faults`, step S4w): the doubt of rule (a) about a
    /// component below a declared constant counts as lasting whatever answers it.
    #[cfg(feature = "instrument-faults")]
    pub(crate) fault_every_pair_lasts: bool,
    /// Planted fault (feature `instrument-faults`, step S4w): rule R1 asks the kind `match_`
    /// alone.
    #[cfg(feature = "instrument-faults")]
    pub(crate) fault_root_aux_only_match: bool,
    /// Planted fault (feature `instrument-faults`, step S4w): rule R1 reads one index, not
    /// `<i>(_<j>)*`.
    #[cfg(feature = "instrument-faults")]
    pub(crate) fault_root_aux_one_index: bool,
    /// Planted fault (feature `instrument-faults`, step S4w): rule R1 is off.
    #[cfg(feature = "instrument-faults")]
    pub(crate) fault_root_aux_off: bool,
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
    /// let doubt = GeneratedDoubt::new(vec![true], Some(Default::default()))
    ///     .with_imported_rewritten(Some(Default::default()))
    ///     .with_imported_variable_let_recs(Some(Default::default()));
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

    /// The record of the structure `c` of the file or of a lower-bound import that records it
    /// (`getStructureInfo?` for a structure outside the toolchain).
    pub fn struct_record(&self, c: &Name) -> Option<&StructureRecord> {
        if self.entered_again.contains(c) {
            return None;
        }
        if let Some(r) = self.structs.get(c) {
            return Some(r);
        }
        self.imported_structs.as_ref()?.get(c)
    }

    /// Third run of step S4v, item 2: `Some(doubt)` when `p` is a structure with parents
    /// whose record the port holds: the component `s` right below it is one Lean refuses or
    /// may have generated exactly when it is a flattened field
    /// (`checkIfShadowingStructureField`, `Lean/Elab/DeclModifiers.lean:256-264`), the
    /// projection of a direct parent (a constant: the subobject field's, or the one
    /// `mkCoercionToCopiedParent` makes, `Lean/Elab/Structure.lean:1410-1441`), on the closed
    /// list of a structure ([`parentless_component_generated`]), a conditional member of it
    /// (`ext`, `ext_iff`, `ofNat`, `ofNat_ctorIdx`), or a written auxiliary name.
    fn inherited_closed_list(&self, p: &Name, s: &str) -> Option<bool> {
        let record = self.struct_record(p).filter(|r| !r.parents.is_empty())?;
        let user = crate::command::names::private_to_user_name(p);
        let below = Name::mk_str(&user, s);
        // The conditional members: the file's own for a structure of the file, else the
        // imports' (not recorded by one of them: in doubt).
        let extra = if self.structs.contains_key(p) {
            self.parentless_extra.contains(&below)
        } else {
            self.imported_parentless
                .as_ref()
                .is_none_or(|(_, extra)| extra.contains(&below))
        };
        #[cfg(feature = "instrument-faults")]
        let dropped = self.fault_inherited_set_dropped;
        #[cfg(not(feature = "instrument-faults"))]
        let dropped = false;
        let inherited = !dropped
            && (record.flattened.iter().any(|f| f == s)
                || record.parents.iter().any(|q| q.proj == s));
        let lowercase = !s.chars().next().is_some_and(char::is_uppercase);
        Some(
            inherited
                || extra
                || (lowercase && parentless_component_generated(s))
                || self.written_aux_holds(s),
        )
    }

    /// The kind of the constant `c` of the file or of a lower-bound import that records it.
    fn kind_of(&self, c: &Name) -> Option<DeclKind> {
        if self.entered_again.contains(c) {
            return None;
        }
        if let Some(k) = self.kinds.get(c) {
            return Some(*k);
        }
        self.imported_kinds.as_ref()?.get(c).copied()
    }

    /// Rule (a) per kind of constant: `Some(doubt)` when the constant `p` has a kind with a
    /// list of its own.
    fn kind_list(&self, p: &Name, s: &str) -> Option<bool> {
        let kind = self.kind_of(p)?;
        let listed = kind.component_generated(s)?;
        #[cfg(feature = "instrument-faults")]
        {
            let inductive = matches!(kind, DeclKind::Inductive | DeclKind::ClassInductive);
            if (inductive && self.fault_inductive_list_empty)
                || (!inductive && self.fault_definition_list_empty)
            {
                return Some(false);
            }
        }
        Some(listed || self.written_aux_holds(s))
    }

    /// Step S4v, entry 4: `Some(extra)` when `p` (a user name) is a structure without parents
    /// of the file or of a lower-bound import that records them; `extra`: whether `p ++ s` is a
    /// conditional member of its closed list.
    ///
    /// The two sets are kept by user name, so a private structure and a public constant of
    /// another module can share a key (found in the third run): the list answers only when
    /// nothing the port holds about the constant `real` itself (its kind, its record, the
    /// extending set) says it is something else; then the wide rule stays. Seventh run: the
    /// constant must be KNOWN as a structure ([`Self::kind_of`]). A constant without a kind (a
    /// `coinductive` predicate, a constant two modules read from text both declare, one of
    /// which Lean may have refused) keeps the wide rule (real Lean: `pl_gen_sumtwice`).
    fn parentless_closed_list(&self, real: &Name, p: &Name, s: &str) -> Option<bool> {
        #[cfg(feature = "instrument-faults")]
        // (`fault_closed_list_on_touched` plants the list without its condition as well: the
        // private form of a touched structure has no kind of its own, `pl_gen_structattr`.)
        let contested_kept = self.fault_contested_names_kept || self.fault_closed_list_on_touched;
        #[cfg(not(feature = "instrument-faults"))]
        let contested_kept = false;
        if (!contested_kept && self.kind_of(real) != Some(DeclKind::Structure))
            || self.kind_of(real).is_some_and(|k| k != DeclKind::Structure)
            || self
                .struct_record(real)
                .is_some_and(|r| !r.parents.is_empty())
            || self.extending.contains(p)
            || self
                .imported_extending
                .as_ref()
                .is_some_and(|set| set.contains(p))
        {
            return None;
        }
        let below = Name::mk_str(p, s);
        if self.parentless.contains(p) {
            return Some(self.parentless_extra.contains(&below));
        }
        let (set, extra) = self.imported_parentless.as_ref()?;
        set.contains(p).then(|| extra.contains(&below))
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
    ///
    /// Step S4v, entry 4 (`pass`): on the pass over the declared constants, below a structure
    /// without parents a lowercase component is in doubt only when it is on the closed list
    /// ([`parentless_component_generated`]); on rule (f)'s pass the list never answers (an
    /// attribute applied later, `attribute [ext] S`, adds below `S`). For a namespace test the
    /// extending clause is dropped (finding B-F8): a namespace is registered only by
    /// `registerNamePrefixes` of an added constant whose last component does not start with
    /// `_` (`Lean/AddDecl.lean:59-72,122`); an inherited field of a subobject parent is no
    /// constant (`checkIfShadowingStructureField` exists for it,
    /// `Lean/Elab/DeclModifiers.lean:256-264`; reviewer B's probe case F, fixture
    /// `pl_gen_nsparent`), and a copied field's projection `S.X` has below it only reserved
    /// names (realized without a namespace, `P1.out`) and the `_default` /
    /// `_inherited_default` functions (`Lean/Structure.lean:296-303`), which register nothing.
    fn component_possibly_generated(&self, p: &Name, s: Option<&str>, pass: Pass) -> bool {
        let Some(s) = s else {
            return true;
        };
        let user_p = crate::command::names::private_to_user_name(p);
        if pass.declared && self.rewritten_holds(&user_p) {
            return true;
        }
        let uppercase = s.chars().next().is_some_and(char::is_uppercase);
        if !uppercase {
            #[cfg(feature = "instrument-faults")]
            let on_touched = self.fault_closed_list_on_touched;
            #[cfg(not(feature = "instrument-faults"))]
            let on_touched = false;
            let list = if pass.declared || on_touched {
                self.parentless_closed_list(p, &user_p, s)
            } else {
                None
            };
            return match list {
                // Third run, item 2: a structure with parents whose flattened fields the
                // port computed as Lean's elaborator does; then item 1: the list of the
                // constant's kind. Both on the pass over the declared constants only (rule
                // (f)'s pass stays wide: an attribute or a command applied later adds names
                // of its own).
                None if pass.declared => self
                    .inherited_closed_list(p, s)
                    .or_else(|| self.kind_list(p, s))
                    .unwrap_or(true),
                None => true,
                Some(extra) => {
                    extra || parentless_component_generated(s) || self.written_aux_holds(s)
                }
            };
        }
        if self.written_aux.contains(s) {
            return true;
        }
        let lower = self.any_lower_bound_import();
        // Third run, item 2: an uppercase component below a structure with parents whose
        // record the port holds is in doubt only as an inherited field, a parent projection
        // or a written name (no generator makes an uppercase suffix).
        let inherited = if pass.declared && !pass.namespace {
            self.inherited_closed_list(p, s)
        } else {
            None
        };
        if let Some(doubt) = inherited {
            return doubt;
        }
        if !pass.namespace {
            if self.extending.contains(&user_p) {
                return true;
            }
            let imported_extending = match &self.imported_extending {
                None => lower,
                Some(set) => set.contains(&user_p),
            };
            if imported_extending {
                return true;
            }
        }
        match &self.imported_aux {
            None => lower,
            Some(set) => set.contains(s),
        }
    }

    /// Whether the definition `c` (a user name) of the file or of a lower-bound import can have
    /// been rewritten by a macro or elaborator from outside the toolchain (`None` of the
    /// imports: every constant when such a module is imported).
    fn rewritten_holds(&self, c: &Name) -> bool {
        self.rewritten.contains_key(c)
            || match &self.imported_rewritten {
                None => self.any_lower_bound_import(),
                Some(set) => set.contains(c),
            }
    }

    /// The recorded name right above or further above `name` (a user name) below which anything
    /// can exist: a rewritten definition or a name a `with_decl_name%` term sets, which need not
    /// be a constant (the anonymous one stands above every name). With `itself` (the question is
    /// for a namespace) also `name`: a constant below it registers it.
    fn below_set_name(&self, name: &Name, itself: bool) -> Option<String> {
        let (n, why) = self.set_name_above(name, itself)?;
        Some(match why {
            Some(why) => format!("a declaration below `{n}` of the file ({why})"),
            None => format!("a declaration below `{n}` of a module outside the toolchain"),
        })
    }

    /// The name [`Self::below_set_name`] answers with, and for one of the file what set it.
    fn set_name_above(&self, name: &Name, itself: bool) -> Option<(Name, Option<&str>)> {
        let mut n = if itself {
            name.clone()
        } else {
            name.get_prefix()
        };
        loop {
            if let Some(why) = self.rewritten.get(&n) {
                return Some((n, Some(why)));
            }
            if self
                .imported_rewritten
                .as_ref()
                .is_some_and(|set| set.contains(&n))
            {
                return Some((n, None));
            }
            if n.is_anonymous() {
                return None;
            }
            n = n.get_prefix();
        }
    }

    /// **Rule R1** (step S4w, part B): whether `first`, the first component of a user name, is
    /// that of an auxiliary constant at the root ([`lists::root_auxiliary`]). It reads nothing
    /// of the file: no mark, no command, no current namespace.
    pub(crate) fn root_aux_in_doubt(&self, first: &str) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            if self.fault_root_aux_off
                || (self.fault_root_aux_only_match && !first.starts_with("match_"))
            {
                return false;
            }
            let two_indices = first
                .rsplit('_')
                .nth(1)
                .is_some_and(|i| !i.is_empty() && i.bytes().all(|b| b.is_ascii_digit()));
            if self.fault_root_aux_one_index && two_indices {
                return false;
            }
        }
        // No root auxiliary has macro scopes (module `scoped`).
        !self.is_a_world() && lists::root_auxiliary(first)
    }

    /// The recorded `let rec` whose constant is `name` (a user name) or a name above it: at the
    /// root (`variable` commands), and, while a stored tactic is known, below any name (the
    /// declaration that uses the tactic). For a `namespace` also one whose constant lies below
    /// `name` and so registers it (`pl_gen_varletrecns`).
    fn below_variable_let_rec(&self, name: &Name, namespace: bool) -> Option<String> {
        if self.imported_variable_let_recs.is_none() && self.any_lower_bound_import() {
            return Some(
                "a module outside the toolchain that records no `let rec` of a `variable` command"
                    .to_string(),
            );
        }
        let stored = self.stored_tactic() != StoredTactic::None;
        if stored && self.let_rec_of_any_name() {
            return Some(
                "a declaration that uses a stored tactic (`autoParam`), where a macro can name a \
                 `let rec`"
                    .to_string(),
            );
        }
        let mut root = name.clone();
        while !root.get_prefix().is_anonymous() {
            root = root.get_prefix();
        }
        if root.last_str().is_some_and(|s| self.root_aux_in_doubt(s)) {
            return Some(
                "an auxiliary declaration of a command that names no declaration \
                 (`mkAuxDeclName`)"
                    .to_string(),
            );
        }
        let imported = self
            .imported_variable_let_recs
            .iter()
            .flat_map(|s| s.iter());
        for rec in self.variable_let_recs.iter().chain(imported) {
            if rec.is_anonymous() {
                continue;
            }
            let hit = |at: &Name, of: &Name| of == at || (stored && of.is_suffix_of(at));
            let mut n = name.clone();
            while !n.is_anonymous() {
                if hit(&n, rec) {
                    let by = if *rec == n {
                        "the definition after a `variable` command whose binder has"
                    } else {
                        "a declaration that uses a stored tactic (`autoParam`) with"
                    };
                    return Some(format!("{by} a `let rec {rec}`"));
                }
                n = n.get_prefix();
            }
            let mut above = rec.get_prefix();
            while namespace && !above.is_anonymous() {
                if hit(name, &above) {
                    return Some(format!("the namespace of a `let rec {rec}`"));
                }
                above = above.get_prefix();
            }
        }
        None
    }

    /// A written auxiliary component of the file or of the lower-bound imports (`None` of the
    /// imports: every component when such a module is imported).
    fn written_aux_holds(&self, s: &str) -> bool {
        if self.written_aux.contains(s) {
            return true;
        }
        match &self.imported_aux {
            None => self.any_lower_bound_import(),
            Some(set) => set.contains(s),
        }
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

    /// The hits recorded since the last call (and empties the record). A poisoned record is one
    /// hit naming no name: the conclusions it held are not known to be free.
    pub fn take_hits(&self) -> Vec<DoubtHit> {
        match self.hits.lock() {
            Ok(mut h) => std::mem::take(&mut *h),
            Err(_) => vec![DoubtHit {
                name: Name::anonymous(),
                namespace: false,
                generator: "a record the port cannot read".to_string(),
                site: AbsentSite::DeclName,
                rule: DoubtRule::Generated,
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

    /// The attribute or command of the file that touched `c`, by name or by a pattern (the
    /// first of them: [`Self::note_touched`] adds no name a pattern stands for).
    fn touched_here(&self, c: &Name) -> Option<&str> {
        self.touched
            .get(c)
            .map(String::as_str)
            .or_else(|| self.pattern_holder(&self.touched_patterns, c))
    }

    /// Rule (f): who applied a declaring attribute or command to the constant `c`
    /// (`is_constant(c)`: `c` is a constant of the set; the fallback of an import that records
    /// no touched constants answers for constants only).
    fn touched_by(&self, c: &Name, is_constant: &dyn Fn(&Name) -> bool) -> Option<String> {
        if let Some(what) = self.touched_here(c) {
            return Some(format!("the {what} of the file"));
        }
        let lower = self.any_lower_bound_import();
        match &self.imported_touched {
            None => (lower && is_constant(c)).then(|| {
                "a module outside the toolchain that records no touched constants".to_string()
            }),
            Some(set) => (lower
                && (set.contains(c)
                    || self
                        .pattern_holder(&self.imported_touched_patterns, c)
                        .is_some()))
            .then(|| "an attribute or command of a module outside the toolchain".to_string()),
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
        self.possibly_generated_rule(name, declared).map(|(g, _)| g)
    }

    /// [`Self::possibly_generated`] with the rule that holds: rules (a) to (d) over the
    /// declared constants, then (a) and (d) over the touched ones (rule (f)).
    ///
    /// ```
    /// use oxilean_syntax::env::generated::{DoubtRule, GeneratedDoubt};
    /// use oxilean_syntax::name::Name;
    /// let doubt = GeneratedDoubt::new(vec![], Some(Default::default()));
    /// let file = |c: &Name| (c.to_string() == "S").then(|| "the file".to_string());
    /// let hit = doubt.possibly_generated_rule(&Name::dotted("S.casesOn"), &file);
    /// assert_eq!(hit.map(|(_, rule)| rule), Some(DoubtRule::Generated));
    /// assert!(doubt.possibly_generated_rule(&Name::dotted("T.casesOn"), &file).is_none());
    /// ```
    pub fn possibly_generated_rule(
        &self,
        name: &Name,
        declared: &dyn Fn(&Name) -> Option<String>,
    ) -> Option<(String, DoubtRule)> {
        let is_constant = |c: &Name| declared(c).is_some() || self.touched_here(c).is_some();
        self.possibly_generated_rule_in(name, declared, &is_constant)
    }

    /// [`Self::possibly_generated_rule`] with the constants of the whole set (`is_constant`,
    /// the toolchain's included): rule (f) answers for those only, and a level whose `c ++ s`
    /// is itself a constant is skipped.
    ///
    /// ```
    /// use oxilean_syntax::env::generated::{DoubtRule, GeneratedDoubt};
    /// use oxilean_syntax::name::Name;
    /// let none = |_: &Name| None;
    /// let toolchain = |c: &Name| c.to_string() == "Add";
    /// // An import outside the toolchain whose summary records no touched constants: every
    /// // constant of the set is in doubt as touched, a name below a non-constant is not.
    /// let doubt = GeneratedDoubt::new(vec![true], Some(Default::default()))
    ///     .with_imported_rewritten(Some(Default::default()))
    ///     .with_imported_variable_let_recs(Some(Default::default()))
    ///     .with_imported_aux(Some(Default::default()))
    ///     .with_imported_extending(Some(Default::default()));
    /// let hit = doubt.possibly_generated_rule_in(&Name::dotted("Add.ext"), &none, &toolchain);
    /// assert_eq!(hit.map(|(_, rule)| rule), Some(DoubtRule::Touched));
    /// assert!(doubt
    ///     .possibly_generated_rule_in(&Name::dotted("Mul.ext"), &none, &toolchain)
    ///     .is_none());
    /// ```
    pub fn possibly_generated_rule_in(
        &self,
        name: &Name,
        declared: &dyn Fn(&Name) -> Option<String>,
        is_constant: &dyn Fn(&Name) -> bool,
    ) -> Option<(String, DoubtRule)> {
        self.possibly_generated_rule_at(name, declared, is_constant, false)
    }

    /// [`Self::possibly_generated_rule_in`] for a name (`namespace` false) or a namespace.
    fn possibly_generated_rule_at(
        &self,
        name: &Name,
        declared: &dyn Fn(&Name) -> Option<String>,
        is_constant: &dyn Fn(&Name) -> bool,
        namespace: bool,
    ) -> Option<(String, DoubtRule)> {
        if name.has_macro_scopes() {
            return self.scoped_rule_at(name, declared, is_constant, namespace);
        }
        // Which names the set holds at all, and which level is not asked because the set holds
        // its name for certain (seventh run: a name that some text declares is not certain).
        let held = |c: &Name| is_constant(c) || declared(c).is_some();
        let certain = |c: &Name| is_constant(c) && declared(c).is_none();
        #[cfg(feature = "instrument-faults")]
        let certain = |c: &Name| certain(c) || (self.fault_doubtful_level_skipped && held(c));
        let pass = Pass {
            declared: true,
            namespace,
        };
        if let Some(g) = self.possibly_generated_core(name, declared, &held, &certain, pass) {
            return Some((g, DoubtRule::Generated));
        }
        let touched = |c: &Name| self.touched_by(c, is_constant);
        let pass = Pass {
            declared: false,
            namespace,
        };
        self.possibly_generated_core(name, &touched, &held, &certain, pass)
            .map(|g| (g, DoubtRule::Touched))
    }

    fn possibly_generated_core(
        &self,
        name: &Name,
        declared: &dyn Fn(&Name) -> Option<String>,
        is_held: &dyn Fn(&Name) -> bool,
        is_certain: &dyn Fn(&Name) -> bool,
        pass: Pass,
    ) -> Option<String> {
        let only_below = !pass.declared;
        if name.has_macro_scopes() || name.is_anonymous() {
            return None;
        }
        let user = crate::command::names::private_to_user_name(name);
        let forms: Vec<&Name> = if user == *name {
            vec![name]
        } else {
            vec![name, &user]
        };
        if !only_below {
            if let Some(who) = self.below_variable_let_rec(&user, pass.namespace) {
                return Some(who);
            }
            if let Some(who) = self.below_set_name(&user, pass.namespace) {
                return Some(who);
            }
        }
        // (a) under a constant of the file or of a lower-bound module, with a component right
        // below it that a generator can have made.
        for form in &forms {
            let mut below: Name = (*form).clone();
            let mut p = form.get_prefix();
            while !p.is_anonymous() {
                // `p ++ s` CERTAIN is no generator's: the doubt lies one level deeper, where
                // the loop has already looked. Seventh run: a constant the port entered from
                // text does not exclude it. Lean may have refused that declaration and hold
                // the generator's constant of the name (`structure Q.below` refused, then the
                // inductive predicate `Q`: Lean's `Q.below` has constructors; real Lean:
                // `pl_gen_belowbase`). Below such a constant the extending clause is dropped,
                // as for a namespace: an inherited field is no constant and has no name below.
                if let Some(who) = declared(&p).filter(|_| !is_certain(&below)) {
                    let s = match below.view() {
                        NameView::Str(_, s) => Some(s),
                        _ => None,
                    };
                    let pass = Pass {
                        namespace: pass.namespace || (below != **form && is_held(&below)),
                        ..pass
                    };
                    if self.component_possibly_generated(&p, s, pass) {
                        let why = self.no_record_text(&p);
                        return Some(format!("a declaration under `{p}` of {who}{why}"));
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
        for (ns, s) in comps.iter().filter(|_| !only_below) {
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
        // (c) an auxiliary component (B-F9: the component, the name above it and, when that is a
        // constant of the file or of a lower-bound module, its declarer).
        let aux = comps.iter().rev().find(|(_, s)| {
            s.as_deref()
                .is_some_and(|s| s.starts_with('_') && s != "_root_")
        });
        if let Some((above, s)) = aux.filter(|_| !only_below) {
            let s = s.as_deref().unwrap_or_default();
            let by = declared(above)
                .map(|who| format!(" of {who}"))
                .unwrap_or_default();
            return Some(format!(
                "an auxiliary declaration `{s}` below `{above}`{by} (`mkAuxDeclName`)"
            ));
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

    /// [`Self::namespace_possibly_generated`] with the rule that holds (a touched constant is a
    /// namespace already when the toolchain declared a name below it; a name the attribute or
    /// command adds below it registers nothing new, so only rule (a) to (d) answer here, and
    /// rule (f) below the touched constant).
    ///
    /// ```
    /// use oxilean_syntax::env::generated::{DoubtRule, GeneratedDoubt};
    /// use oxilean_syntax::name::Name;
    /// let doubt = GeneratedDoubt::new(vec![], Some(Default::default()));
    /// let file = |c: &Name| (c.to_string() == "f").then(|| "the file".to_string());
    /// let constant = |c: &Name| file(c).is_some();
    /// // `f.match_1` registers the namespace `f`.
    /// let hit = doubt.namespace_possibly_generated_rule(&Name::dotted("f"), &file, &constant);
    /// assert_eq!(hit.map(|(_, rule)| rule), Some(DoubtRule::Generated));
    /// assert!(doubt
    ///     .namespace_possibly_generated_rule(&Name::dotted("g"), &file, &constant)
    ///     .is_none());
    /// ```
    pub fn namespace_possibly_generated_rule(
        &self,
        ns: &Name,
        declared: &dyn Fn(&Name) -> Option<String>,
        is_constant: &dyn Fn(&Name) -> bool,
    ) -> Option<(String, DoubtRule)> {
        if ns.has_macro_scopes() || ns.is_anonymous() {
            return None;
        }
        if let Some(who) = declared(ns) {
            return Some((
                format!("an auxiliary declaration under `{ns}` of {who}"),
                DoubtRule::Generated,
            ));
        }
        self.possibly_generated_rule_at(ns, declared, is_constant, true)
    }
}

/// Which pass of rule (a) asks (step S4v, entry 4): over the declared constants or over the
/// touched ones (rule (f)), for a name or for a namespace.
#[derive(Clone, Copy, Debug)]
struct Pass {
    declared: bool,
    namespace: bool,
}
