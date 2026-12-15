# Library dump records (lean-library-dump, Lean v4.37.0-rc1)

This file is the complete description of what `librarydump` writes. A reader needs nothing else.
All files are UTF-8, one JSON object per line (`\n`), no blank lines. Lean's `Json.compress`
writes every object with its keys sorted, so the order of keys on a line is not significant
and the first key of a line is not a record type tag: identify a record by the keys it has.

## 1. Files of one dump directory

| file | written by | contents |
|---|---|---|
| `Init.ndjson` | private run | the export: lean4export format 3.1.0 (section 2), every constant the dump **owns** (its first module, in the dump's environment, is one of the dump's own modules) except the excluded ones (section 3). With bases (`bases.tsv`) the file is not a self-contained lean4export file: a constant a base owns is not written, a reference to it is an `in` name record resolved by name against the base's export of the same level; a checker reads the bases' exports first, lowest first |
| `Init.extra.ndjson` | private run | pool records (`in`, `il`, `ie`) that the private tables need and the export did not write; numbering continues the export's |
| `tables.private/<table>.jsonl` | private run | one file per table (section 4), records in production order |
| `tables.private/TABLES.tsv` | private run | `table<TAB>extension`: each table and the Lean extension(s) it reads |
| `modules.txt` | private run | the modules the dump owns, in environment order, one per line, each as a name key (section 2.4): the 678 modules of `import Init`; Std's 504 own modules. The dump's environment is the bases' `modules.txt` (in `bases.tsv` order) followed by this file |
| `Init.exported.ndjson` | exported run | the export at the exported level (section 5) |
| `Init.exported.extra.ndjson` | exported run | like `Init.extra.ndjson`, continuing `Init.exported.ndjson` |
| `tables.exported/<table>.jsonl`, `TABLES.tsv` | exported run | the same tables at the exported level, plus `visibility` |
| `Init.server.extra.ndjson` | server run | pool records the server tables need beyond `Init.exported.ndjson` (whose numbering it continues; the server run's own export is checked byte for byte against `Init.exported.ndjson` and not kept, section 5) |
| `tables.server/<table>.jsonl`, `TABLES.tsv` | server run | the same tables at the server level |
| `root-module.txt` | `run.sh dump` | the root module the dump was made for (the argument `ROOT`; `Init` here), as a name key; every `Init.*` file name above is `<ROOT>.*`. One root per line; this version writes one line and a reader refuses another count |
| `bases.tsv` | `run.sh dump` | the pin of the bases of a layered dump (section 3): a header line `root<TAB>modules<TAB>modules_sha256<TAB>manifest_sha256`, then one line per base, lowest first: the base's root (name key), the number of lines of its `modules.txt`, the SHA-256 of its `modules.txt` and of its `MANIFEST.tsv`. Std's: one line, `["Init"]`, `678`, `3de78f0c…`, `d14fec73…`. Absent: the dump has no base and is self-contained (Init's) |
| `MANIFEST.tsv` | `run.sh dump` | `path, sha256, lines, bytes, gzip9_bytes` of every file above, `bases.tsv` included |
| `logs/` | `run.sh` | stdout/stderr per process, `time.log` |

**Three pool spaces** (the server space extends the exported one). The private files (`Init.ndjson` + `Init.extra.ndjson` + `tables.private/`)
share one index space. The exported files (`Init.exported.ndjson` + `Init.exported.extra.ndjson`
+ `tables.exported/`) share another. Exception: in `tables.exported/visibility.jsonl` the
`module` and `name` fields are indices of the **private** space (section 5.2). The server files
(`Init.exported.ndjson` + `Init.server.extra.ndjson` + `tables.server/`) share a third: an index
below the end of the exported export refers into `Init.exported.ndjson`, a higher one into
`Init.server.extra.ndjson`. Index spaces are per dump directory and start at 0; no index refers into
another dump (a layered dump refers to a base's constant by an `in` name record). Exact sharing
(2.3) holds inside one file; an expression used by two libraries has a record in each.

**Reading order.** Read the export first, then its extra file, keeping one array per pool; then
the tables. The extra file's first `in` index is the export's last `in` index + 1 (the same for
`il` and `ie`); a reader must check that every index equals the array length when it is read
(the tool's own reader does, `LD/Basic.lean` `readExportNames`).

## 2. Pool and declaration records (lean4export format 3.1.0)

Source: `src/lean/LeanExport/Basic.lean` of the pinned toolchain (`getIdx`, `dumpName`,
`dumpLevel`, `dumpExprAux`, `dumpConstant`). The first line of an export is
`{"meta":{"exporter":{"name":"lean4export","version":"3.1.0"},"format":{"version":"3.1.0"},"lean":{"githash":"…","version":"4.37.0-rc1"}}}`.

### 2.1 Names (`in`)
Index 0 is the anonymous name and has no record.
- `{"in":i,"str":{"pre":p,"str":s}}` is `Name.str (name p) s`.
- `{"in":i,"num":{"pre":p,"i":k}}` is `Name.num (name p) k`.

### 2.2 Levels (`il`)
Index 0 is `Level.zero` and has no record.
- `{"il":i,"succ":l}`, `{"il":i,"max":[l1,l2]}`, `{"il":i,"imax":[l1,l2]}`, `{"il":i,"param":n}` (n a name index).

### 2.3 Expressions (`ie`)
Index 0 is a real record (no implicit expression). Children always have smaller indices.
- `{"ie":i,"bvar":k}`; `{"ie":i,"sort":l}`; `{"ie":i,"const":{"name":n,"us":[l…]}}`
- `{"ie":i,"app":{"fn":e,"arg":e}}`
- `{"ie":i,"lam":{"name":n,"type":e,"body":e,"binderInfo":b}}`, same for `forallE`;
  `b` is `"default"`, `"implicit"`, `"strictImplicit"` or `"instImplicit"`
- `{"ie":i,"letE":{"name":n,"type":e,"value":e,"body":e,"nondep":bool}}`
- `{"ie":i,"proj":{"typeName":n,"idx":k,"struct":e}}`
- `{"ie":i,"natVal":"<decimal>"}`, `{"ie":i,"strVal":s}`
- `{"ie":i,"mdata":{"data":kv,"expr":e}}`: `kv` is `KVMap.toJson` as LeanExport calls it, an
  object from key text to the value's text, e.g. `{"borrowed":"Lean.DataValue.ofBool true"}`:
  the value is Lean's `repr` text of the `DataValue`, not decoded. A `Syntax` value's text
  (`_recApp`, `_patWithRef`: 345 in Init) includes its `SourceInfo` positions, e.g.
  `Lean.SourceInfo.synthetic { byteIdx := 1930 } …`, which `Expr.equal` ignores (below). The dump runs with `exportMData` **on**: every `mdata` node of a
  type, a value and a recursor rule is kept (gate G-7 counts them).

**Sharing (gatekeeper GK-1).** An expression gets a new index only when no earlier expression has
the same record: the pool (`LD/Basic.lean` `exprIdx`, a port of LeanExport's `dumpExprAux`) is
keyed by the record's compressed JSON without its `ie`, i.e. by what Lean's `Expr.equal`
distinguishes (`src/kernel/expr_eq_fn.cpp:61-64,93-99`: binder names, binder infos, `mdata` data
and `letE` `nondep` all count). One place where the key is finer than `Expr.equal`: a `Syntax`
value in `mdata` is compared by `Syntax.structEq` (`Init/Meta/Defs.lean:520-527`, via the derived
`BEq DataValue`, `src/kernel/expr_eq_fn.cpp:182-191`), which ignores `SourceInfo`, while its `repr`
text carries the positions, so two terms differing only there get two records (nothing is lost;
only sharing is). Every binder in the export is the declaration's own
(gate CONST-HASH, section 10). LeanExport's own pool shares by `BEq Expr` = `Expr.eqv`, which
ignores binder names and binder infos; the dump does not use it. The writer of `oxilean-export`
writes such a file again byte for byte (default or `exact` mode), and in its strip mode writes
byte for byte what LeanExport writes without `--export-mdata` (`run.sh leanexport-ref`).

### 2.4 Name keys
Files that hold a name as text (`modules.txt`, the probe's TSV files, gate reports) use the
**name key**: the compressed JSON array of the components, strings as strings and numeric
components as numbers, e.g. `["_private","Init","Data","Format","Basic",0,"Std","Format","WorkItem"]`.

### 2.5 Declarations
Written by `dumpConstant`, which first writes every constant the declaration depends on
(`dumpDeps` of its type and value), so the file order is **dependency-first**, not module order
(the `constant` table, section 4.1, gives the module order).
- `{"axiom":{"name","levelParams":[n…],"type":e,"isUnsafe":bool}}`
- `{"def":{"name","levelParams","type","value":e,"hints":h,"safety":s,"all":[n…]}}`;
  `h` is `"opaque"`, `"abbrev"` or `{"regular":k}`; `s` is `"safe"`, `"unsafe"`, `"partial"`
- `{"thm":{"name","levelParams","type","value","all"}}`
- `{"opaque":{"name","levelParams","type","value","all","isUnsafe"}}`
- `{"quot":{"name","levelParams","type","kind":k}}`, k `"type"`, `"ctor"`, `"lift"`, `"ind"`;
  the four are written together after `Eq`
- `{"inductive":{"types":[T…],"ctors":[C…],"recs":[R…]}}`: one mutual block;
  T = `{"name","levelParams","type","numParams","numIndices","all","ctors","numNested","isRec","isReflexive","isUnsafe"}`,
  C = `{"name","levelParams","type","induct","cidx","numParams","numFields","isUnsafe"}`,
  R = `{"name","levelParams","type","all","numParams","numIndices","numMotives","numMinors","rules":[{"ctor":n,"nfields":k,"rhs":e}…],"k":bool,"isUnsafe":bool}`
  (the exact key list is in `LeanExport/Basic.lean`, `dumpConstant`, `.inductInfo`).

Counting rule (gate G-4): each type, constructor and recursor of an `inductive` block is one
constant; each other declaration line is one constant.

## 3. Which constants the export holds

`LD/Run.lean` `constantList`: modules in environment order (`env.header.moduleNames`), within a
module its `.olean` order (`ModuleData.constNames`). A name realized in several modules (120
theorem names in Init, 165 extra rows) is exported once: the record is the copy `env.find?`
resolves, which is the **last** subsuming copy in module order (`resolveImportedEntry`,
`Lean/Environment.lean:2707-2714`), attributed to the **first** module that has the name
(`getModuleIdxFor?`); the copies are in `constant_copy` (4.1). Left out (plan D7; gatekeeper GK-14): the dump excludes by the safety field,
`LD/Basic.lean` `exclusion`: every constant with `ConstantInfo.isUnsafe` (reason `"isUnsafe"`) and
every definition with `ConstantInfo.isPartial` (safety `partial`, `Lean/Declaration.lean:439`;
reason `"partial"`; LeanExport would export these). The probe lists the excluded constants by a
second, independent rule: `isUnsafe`, or `Lean.Compiler.isUnsafeRecName?`
(`Lean/Compiler/Old.lean:51`, the compiler's `_unsafe_rec` auxiliaries; reason
`isUnsafeRecName`); gate G-4 of `check_dump.py` compares the two as name sets (Init: 531 = 531).
Counts for Init: 69,587 `constNames` rows, 69,422 distinct names, 674 excluded (531 partial defn =
`isUnsafeRecName`, 125 unsafe defn, 10 unsafe opaque, 8 unsafe axiom), **68,748 exported**
(axiom 4, ctor 840, defn 18,354, induct 614, opaque 255, quot 4, rec 616, thm 48,061).

**Layered dumps** (`run.sh dump OUT ROOT BASE_DIR…`; Std over Init). The environment is
`importModules (bases' roots ++ [ROOT])`, the module list a file's `import Std` gets (a `prelude`
importer of `Std` alone reaches only 507 of Init's 678 modules, in another order). The tool asserts
that the bases' `modules.txt`, concatenated, is the exact prefix of the environment's module list
(exit 7 otherwise). The dump **owns** a constant whose first module (`getModuleIdxFor?`) is one of
its own modules (`TabState.skipBelow`, `LD/Basic.lean`): only those are written, every table holds
own modules' entries only (the process tables `builtin_simproc`, `builtin_simproc_decl` and `option`
in full), and a base's constant is an `in` name record. The literal dependencies (`Nat`, `String`,
their constructors) and the `Quot` package are a base's and are not written again. Std's counts
(own = its 504 modules; environment 1,182 modules = 678 + 504): private 122,321 constants in the
environment, 1,117 excluded; own `constNames` rows 52,977, own names 52,899, own excluded 443 (107
`isUnsafe` + 336 `partial`, all definitions), **52,456 exported** (ctor 911, defn 15,096, induct 459,
opaque 176, rec 461, thm 35,353); exported and server level: 98,091 in the environment, 888
excluded, own rows 43,277, own excluded 362, **42,837 exported**. The environment is not Init's
plus Std's declarations in one place: `Nat.repeat.eq_def`, an Init constant, has another value in
the `[Init, Std]` environment, because a Std module realized it again and Lean keeps the last copy;
24 names (39 rows of Std modules) are theorems an Init module declares first and a Std module
again (cross-library copies), 39 names have two rows inside Std (78 rows); `constant_copy` holds all
117 own rows of these 63 names. Gates of a layered dump: G-L1 (module ownership, `bases.tsv`
against the given bases, the `constant` rows against the `.olean` bytes) and G-L2 (no name in two
exports; the cross-library copies) of `gates/check_layered.py`, G-1b (`gates/check_g1b.py`: a base
module's per-module data does not depend on the environment), and the other gates with `--base`.

## 4. Tables

The tables are the environment extensions' entries of the modules of `Init` (their `.olean`
data). What the `lean` binary registers for itself at start-up (`builtin_initialize`: the builtin
parsers, term and command elaborators, tactics, macros, delaborators and attributes of `Lean.*`)
lives in the binary's own tables (process-wide `IO.Ref`s), not in any module of `Init`. Of
these the dump holds two, `builtin_simproc` and `builtin_simproc_decl` below (no `module`, read
from the dumping process's refs); the other builtin tables of the `lean` binary are not in the
dump.

Common fields:
- `module`: name index of the module the entry belongs to (`null` for tables that are not module
  entries: `builtin_simproc`, `builtin_simproc_decl`, `option`, `dangling`); always one of the
  dump's own modules (a base's module occurs only inside `module.imports`).
- `pos`: the entry's position among that module's entries of that extension, i.e. Lean's own
  order (`PersistentEnvExtension.getModuleEntries`, `Lean/Environment.lean:2011`). Records of a
  table are written module by module in environment order, by `pos` within a module.
- `scope` (scoped extensions only): `"global"`, or `"scoped"` with `ns` (name index of the
  namespace); `ScopedEnvExtension.Entry`, `Lean/ScopedEnvExtension.lean:17`.
- Name fields are name indices; fields called `val`, `type`, `value`, `proof`, `autoParam` in the
  tables below are expression indices; optional fields are `null` when absent.
- `keys` / `path`: arrays of discrimination-tree keys (`DiscrTree.Key`,
  `Lean/Meta/DiscrTree/Types.lean:36`): `{"const":{"name":n,"arity":k}}`,
  `{"fvar":{"id":n,"arity":k}}`, `{"lit":{"natVal":"<decimal>"}}` or `{"lit":{"strVal":s}}`,
  `{"proj":{"struct":n,"idx":k,"arity":k}}`, or one of the strings `"star"`, `"other"`, `"arrow"`.
- Declaration ranges: `{"pos":{"line","column"},"charUtf16","endPos":{"line","column"},"endCharUtf16"}`.

### 4.1 Tables that are not extension entries (`LD/Run.lean` `otherTables`)
| table | fields | source |
|---|---|---|
| `module` | `module`, `idx` (the index in the dump's environment; with bases the first own module has `idx` = the sum of `bases.tsv`'s `modules` column, 678 for Std), `isModule`, `imports`: `[{"module":n,"public":bool,"meta":bool,"all":bool}]` in `.olean` order | `ModuleData.imports` (`Import.isExported/isMeta/importAll`) |
| `constant` | `module`, `pos` (index in `constNames`), `name`, `kind` (`axiom defn thm opaque quot induct ctor rec`; of the constant `env.find?` resolves the name to, so a theorem realized in several modules has its resolved kind in every row; the module's own copy is in `constant_copy`), `first` (no earlier module of the environment, base modules included, has the name), `excluded` (`null`, `"isUnsafe"`, `"partial"`; section 3) | `ModuleData.constNames`; one row per `constNames` row of the own modules. A row with `first` false whose first module is a base's is a cross-library copy (Std: 39 rows, 24 names) |
| `builtin_simproc_decl` | `declName`, `keys`; sorted by name text | `Simp.builtinSimprocDeclsRef` (`Simproc.lean:23-34`). This table, `builtin_simproc` and `option` are the state of the dumping process after importing the dump's environment; every dump, a layered one included, writes them in full |
| `builtin_simproc` | `set` (`"simprocs"`, `"seval"`), `phase` (`"pre"`, `"post"`), `seq` (position in `DiscrTree.toArray`), `path` (the tree path), `declName`, `post`, `keys` | `Simp.builtinSimprocsRef`, `builtinSEvalprocsRef` (`Simproc.lean:116-119`) |
| `option` | `name`, `type` (`Bool String Name Nat Int Syntax`), `default` (text: `true`, a decimal, a JSON string, a name key), `declName`, `descr`, `deprecation` (`null` or `{"since","text","newName"}`); sorted by name text | `getOptionDecls` (`Lean/Data/Options.lean:126`), every option (700 in Init; it replaces `linter_option`, which held the `linter` options only; GK-8 (3)) |
| `constant_copy` | `module`, `pos`, `name`, `kind`, `rowKind`, `excluded`, `levelParams`, `type`, `value` (or `null`), `envCopy`, and per kind `all`, `hints`, `safety`, `isUnsafe` | for every name with rows in several modules (a theorem realized in several modules: 120 names, 285 rows in Init), each module's own copy `ModuleData.constants[k]`; `envCopy`: it is the copy `env.find?` resolves (`resolveImportedEntry`, `Lean/Environment.lean:2707`), the one the export holds (GK-6 (2)). With bases: for every name with rows in several modules of the environment (base modules count), the copy of each **own** module (Std: 117 rows of 63 names). A module's own copy of a name is its `constant_copy` row when it has one, else the declaration in the export of the dump that owns the module. `envCopy` refers to the dump's environment and means equality with the copy the environment resolves: a cross-library row with `envCopy` true whose record differs from the base's declaration is a base constant that this library's environment resolves differently (Std over Init: `Nat.repeat.eq_def`, the value only); at the exported and server level two cross-library names (`InvImage.eq_1`, `Std.IterM.finitelyManySteps.congr_simp`) have no own row with `envCopy` true: the environment resolves them to the base's copy |
| `dangling` | `name` (a listed declaration, an own one), `part` (`"type"`, `"value"`, `"rule"`), `missing` (a constant that part uses and the dump's environment, bases included, does not have; Std: 746 records, 214 distinct missing constants, 349 declarations) | `Expr.getUsedConstants` + `env.find?`; empty at the private level |

### 4.2 Extension tables (`LD/Tables.lean`; `TABLES.tsv` names each extension)
| table | extension | fields besides `module`, `pos` |
|---|---|---|
| `protected` | `Lean.protectedExt` | `name` |
| `namespace` | `Lean.namespacesExt` | `name` |
| `alias` | `Lean.aliasExtension` | `alias`, `target` |
| `original_const_kind` | `Lean.privateConstKindsExt` | `name`, `kind` (`defn thm axiom opaque quot induct ctor recursor`) |
| `reducibility` | `reducibilityCore` / `reducibilityExtra` | `ext` (`"core"` / `"extra"`), `scope` (always `"global"` for core), `name`, `status` (`reducible semireducible irreducible implicitReducible instanceReducible`) |
| `class` | `Lean.classExtension` | `name`, `outParams` [nat], `outLevelParams` [nat] |
| `instance` | `Lean.Meta.instanceExtension` | scope, `globalName`, `val` (expr), `priority`, `synthOrder` [nat], `attrKind` (`global local scoped`), `keys` |
| `default_instance` | `Lean.Meta.defaultInstanceExtension` | `className`, `instanceName`, `priority` |
| `structure` | `Lean.structureExt` | `name`, `fieldNames` [n], `fieldInfo` [{`fieldName`,`projFn`,`subobject` (n/null),`binderInfo`,`autoParam` (expr/null)}], `parentInfo` [{`structName`,`subobject` (bool),`projFn`}] |
| `projection_fn` | `Lean.projectionFnInfoExt` | `name`, `ctorName`, `numParams`, `i`, `fromClass` |
| `aux_parent_proj` | `Lean.auxParentProjInfoExt` | `name`, `numParams`, `fromClass` |
| `aux_recursor` | `Lean.auxRecExt` | `name` |
| `sparse_cases_on` | `Lean.sparseCasesOnExt` | `name` |
| `sparse_cases_on_info` | `Lean.Meta.sparseCasesOnInfoExt` | `name`, `indName`, `majorPos`, `arity`, `insterestingCtors` [n] (Lean's spelling) |
| `no_confusion` | `Lean.noConfusionExt` | `name`, `info`: `{"regular":{"arity","lhs","rhs"}}` or `{"perCtor":{"arity","fields"}}` |
| `rec_ext` | `recExt` | `name` |
| `matcher_like` | `Lean.Meta.matcherLikeExt` | `name` |
| `matcher` | `Lean.Meta.Match.Extension.extension` | `name`, `numParams`, `numDiscrs`, `altInfos` [{`numFields`,`numOverlaps`,`hasUnitThunk`}], `uElimPos` (nat/null), `discrInfos` [{`hName` (n/null)}], `overlaps` [[alt, [alts]]] sorted by alt |
| `structural_eqn_info` | `Lean.Elab.Structural.eqnInfoExt` | `name`, `declName`, `levelParams` [n], `type`, `value`, `recArgPos`, `declNames` [n], `fixedParamPerms` |
| `wf_eqn_info` | `Lean.Elab.WF.eqnInfoExt` | `name`, `declName`, `levelParams`, `type`, `value`, `declNames`, `declNameNonRec`, `argsPacker`: {`varNamess`: [[n]]}, `fixedParamPerms` |
| `partial_fixpoint_eqn_info` | `Lean.Elab.PartialFixpoint.eqnInfoExt` | `name`, `declName`, `levelParams`, `type`, `value`, `declNames`, `declNameNonRec`, `fixedParamPerms`, `fixpointType` [`partialFixpoint`/`coinductiveFixpoint`/`inductiveFixpoint`], `fixEq` (n/null) |
| `structural_rec_arg_pos` | `Lean.Meta.structuralRecArgPosExt` | `name`, `argPos` |
| `eqn_options` | `Lean.Meta.eqnOptionsExt` | `name`, `options` [[n, value]], value one of `{"string"}`,`{"bool"}`,`{"name"}` (n),`{"nat"}`,`{"int"}` (decimal text),`{"syntax"}` (text) |
| `congr` | `Lean.Meta.congrExtension` | scope, `theoremName`, `funName`, `hypothesesPos` [nat], `priority` |
| `simproc_decl` | `Lean.Meta.Simp.simprocDeclExt` | `declName`, `keys` |
| `ext` | `Lean.Meta.Ext.extExtension` | scope, `declName`, `priority`, `keys` |
| `refl`, `symm` | `Lean.Meta.Rfl.reflExt`, `Lean.Meta.Symm.symmExt` | scope, `name`, `keys` |
| `defeq`, `backward_defeq` | `Lean.defeqAttr`, `Lean.backwardDefeqAttr` | `name` |
| `elab_as_elim`, `elab_without_expected_type`, `match_pattern`, `coe_decl` | `Lean.Elab.Term.elabAsElim`, `Lean.Elab.Term.elabWithoutExpectedTypeAttr`, `Lean.matchPatternAttr`, `Lean.Meta.coeDeclAttr` | `name` |
| `coe` | `Lean.Meta.coeExt` | scope, `name`, `numArgs`, `coercee`, `type` (`coe coeFun coeSort`) |
| `custom_eliminator` | `Lean.Meta.customEliminatorExt` | scope, `induction`, `typeNames` [n], `elimName` |
| `deprecated` | `Lean.Linter.deprecatedAttr` | `name`, `newName` (n/null), `text` (string/null), `since` (string/null) |
| `unification_hint` | `Lean.Meta.unificationHintExtension` | scope, `keys`, `val` (a **name**: the hint declaration) |
| `recursor` | `Lean.Meta.recursorAttribute` | `name`, `majorPos` |
| `macro`, `app_unexpander`, `delab` | `Lean.Elab.macroAttribute`, `Lean.PrettyPrinter.Delaborator.appUnexpanderAttribute`, `…delabAttribute` | scope, `key` (n: syntax kind / constant), `declName` |
| `decl_range` | `Lean.declRangeExt` | `name`, `range`, `selectionRange` |
| `doc_string` | `Lean.docStringExt` | `name`, `doc` |
| `inherit_doc` | `Lean.inheritDocStringExt` | `name`, `target` |
| `module_doc` | `Lean.moduleDocExt` | `doc`, `declarationRange` |
| `simp` | every set of `simpExtensionMapRef` plus the four `norm_cast` sets (sorted by name text; `TABLES.tsv` lists them) | `set` (n: the extension name, as registered, so a private one is `_private.<M>.0.<n>`), scope, `entry`: `{"thm":{keys,levelParams,proof (expr),priority,post,perm,origin,rfl,backwardRfl}}` or `{"toUnfold":n}` or `{"toUnfoldThms":{"name":n,"thms":[n]}}`; `origin` is `{"decl":{"name","post","inv"}}`, `{"fvar":n}`, `{"stx":{"id":n,"ref":text}}` or `{"other":n}` |
| `simproc` | every set of `simprocExtensionMapRef` | `set`, scope, `declName`, `post`, `keys` |

`fixedParamPerms` = `{"numFixed":k,"perms":[[nat/null…]…],"revDeps":[[[nat…]…]…]}` (`Elab.FixedParamPerms`).

Derived facts a reader must apply as Lean does (checked by gate G-1 against Lean's predicates):
the reducibility status of a constant is its `extra` global entry if any, else its `core`
entry, else `semireducible`; `isInstance` = a global `instance` entry with that `globalName`
(Init: 3,095 entries = 3,028 global + 67 scoped; the global ones name 3,015 instances, 13 twice);
`isAuxRecursor` = an `aux_recursor` entry or one of `Eq.ndrec`, `Eq.ndrec_symm`, `Eq.ndrecOn`
(`Lean/AuxRecursor.lean:32-38`); `isRecCore` = the constant is a recursor (the `rec_ext` tag is
a different fact); `decl_range` also has 48 names `<Structure>.<field>` of inherited fields that
are not constants.

### 4.3 Tables added by the gatekeeper's fixes (`LD/Tables.lean` `extraTables`, GK-8)
| table | fields | extension |
|---|---|---|
| `pp_using_anonymous_constructor`, `pp_nodot`, `meta`, `completion_black_list`, `noncomputable` | `name` | `ppUsingAnonymousConstructorAttr`, `ppNoDotAttr`, `metaExt`, `completionBlackListExt`, `noncomputableExt` |
| `identifier_suggest_incorrect_to_existing` | `incorrect`, `existing` (names) | `identifierSuggestForAttr.incorrectToExisting` |
| `identifier_suggest_existing_to_incorrect` | `existing`, `incorrect` (names) | `identifierSuggestForAttr.existingToIncorrect` |
| `deprecated_arg` | `declName`, `oldArg`, `newArg`, `text`, `since` | `Elab.deprecatedArgExt` |
| `deprecated_syntax`, `deprecated_syntax_replacement` | `kind`, `text`, `since` / `kind`, `declName` (`null` when the entry names no replacement: Lean's entry is `SyntaxNodeKind × Option Name`, `Lean/Elab/DeprecatedSyntax/Basic.lean:52`; Init has none, Std has such rows) | `Elab.deprecatedSyntaxExt`, `deprecatedSyntaxReplacementExt` |
| `deprecated_module` | `deprecated`, `message`, `since` (one row per module) | `deprecatedModuleExt` |
| `exported_axioms` | `name`, `axioms` | `exportedAxiomsExt` |
| `attribute` | `builderId`, `ref`, `args` (`DataValue`s: `{"string"|"bool"|"name"|"nat"|"int"|"syntax": v}`) | `attributeExtension` |
| `verso_doc_string` | `name`, `markdown` (the docstring as Lean renders it, `Lean.Doc.ToMarkdown`) | `versoDocStringExt` |
| `recommended_spelling`, `recommended_spelling_by_name` | `spelling` / `name`, `spellings` (`{"notation","recommendedSpelling","additionalInformation"}`) | `Parser.Term.Doc.recommendedSpellingExt`, `…ByNameExt` |
| `tactic_alternative`, `tactic_tag`, `tactic_doc_ext`, `tactic_name` | `tactic` with `canonical` / `tag` / `extensions` / `name` | `Parser.Tactic.Doc.tacticAlternativeExt`, `tacticTagExt`, `tacticDocExtExt`, `tacticNameExt` |
| `extern` | `name`, `entries` (`{"adhoc":b}`, `{"inline":{"backend","pattern"}}`, `{"standard":{"backend","fn"}}`, `"opaque"`) | `externAttr` |
| `implemented_by` | `name`, `impl` | `Compiler.implementedByAttr` |
| `congr_kinds` (round 2) | `name` (a realized congruence theorem), `kinds` (`fixed fixedNoParam eq cast heq subsingletonInst`) | `Meta.congrKindsExt` (`MapDeclarationExtension (Array CongrArgKind)`, `Lean/Meta/CongrTheorems.lean:16-40,403`) |
| `fun_ind_info` (round 2) | `name`, `funName`, `funIndName`, `levelMask` (booleans), `params` (`dropped param target`) | `Meta.funIndInfoExt` (`MapDeclarationExtension FunIndInfo`, `Lean/Meta/Tactic/FunIndInfo.lean:23-46`) |
| `monotone` (round 2) | `scope`, `ns`, `name`, `keys` (as `refl`) | `Meta.Monotonicity.monotoneExt` (`SimpleScopedEnvExtension (Name × Array DiscrTree.Key)`, `Lean/Elab/Tactic/Monotonicity.lean:29`) |
| `method_specs` (round 2) | `name` (an instance), `clsName`, `privateSpecs` | the private `methodSpecsAttr` (`ParametricAttribute MethodSpecsAttrData`, `Lean/Meta/MethodSpecs.lean:89-93,115`) |

Every table of sections 4.2 and 4.3 is compared record by record with a second Lean route at every
level by `gates/check_table_values.py` (GK-3: the probe's `values` mode reads each module's `.olean`
part again and writes each entry with its own serializer, names as `{"N": …}` and expressions as
their full structural hash, section 10); the docstring of every constant assembled from
`doc_string`, `inherit_doc`, `verso_doc_string`, `tactic_alternative`, `tactic_doc_ext` and
`recommended_spelling_by_name` is compared with `findDocString?` by `gates/check_docs.py`.

## 5. The three levels (gatekeeper GK-9)

Lean 4.37 has three `.olean` levels (`OLeanLevel`, `Lean/Environment.lean:1896-1903`): `exported`
(the `.olean` part a `module` importer reads), `server` (also the `.olean.server` part: what the
language server reads for `module` files: declaration ranges, doc strings, `inherit_doc`, module
docs) and `private` (also `.olean.private`: everything; what a non-module importer reads). The
dump writes the tables of all three (`tables.private/`, `tables.exported/`, `tables.server/`).
The server level's constants are the exported level's (`ImportedModule.mainModule?`,
`Lean/Environment.lean:2429-2433`): `run.sh dump-level server` checks its export byte for byte
against `Init.exported.ndjson` and keeps only `Init.server.extra.ndjson`, whose name and expression
pools continue the exported export's numbering. Tables that differ between the levels in Init:
`decl_range`, `doc_string`, `inherit_doc`, `module_doc` and `verso_doc_string` are empty at the
exported level and filled at the server and private levels; every other table differs only by the
constants a level drops (`expected-tables.{private,exported,server}.tsv` of the probe give the
counts per module).

### 5.1 How it is loaded
`importModules` with `level := .exported`, importing every module of the bases' `modules.txt` and
then of the dump's `modules.txt` as a plain `public import` (`isExported := true`, no `all`, no `meta`): the view a module file gets of its
imports. Each module contributes its exported `.olean` part: private constants are absent,
theorems and non-exposed definitions are axioms (`hasValue` false), extension entries are those
the module exports. The export holds the exported environment's constants by the rules of
section 3 (54,366 for Init; 42,837 own constants for Std, of 98,091 in its environment). An exposed value can use a private constant this level does not
load; LeanExport runs with `--ignore-missing` at this level only and the `dangling` table lists
every such use (Init: 1,498 records, 492 distinct missing constants, 614 declarations). Any other
missing constant would be a PANIC; `run.sh` fails on one.

### 5.2 `visibility` (exported run only)
One record per own private `constant` row (`tables.private/constant.jsonl`), in that order (Std: 52,977). `module`, `name` are
**private-space** name indices (copied from the private row); `pos`, `kind` are the private
row's; `visible`: the module's exported part has the name; `value`: `"exposed"` (has a value at
this level), `"hidden"` (has a value at the private level only: defn/thm/opaque), `"none"`
(no value at either level, or not visible); `exportedKind`: the kind at this level (`null` when
not visible). The probe established over all of Init that the exported level only drops
constants and hides values: 0 type or value changes for safe constants; the only other
difference is the 97 excluded partial definitions (`_unsafe_rec`), which the exported part has as
`isUnsafe` axioms (counted as `hidden`).

## 6. `librarydump file` (wave E0 parts 1c and 1f)

How the file is run: `Parser.parseHeader`, `processHeader` with `leakEnv := true`, `mainModule :=`
the file stem (or `--main-module`), options `{Elab.async := <mode>}` plus `-D` options (a `-D
Elab.async=…` that contradicts `--async` is refused, exit 2), then
`Language.Lean.processCommands` (`Lean/Language/Lean.lean:797`), the infoview oracle's recorder
(`tools/infoview-oracle/Recorder.lean`).

The mode is an argument (`--async true|false`, required) and is written into the summary
(`elabAsync`), because Lean names some auxiliary declarations differently in the two modes
(gatekeeper GK-10). Which gate compares with which mode:
- **G-Y** (the yardstick against the infoview oracle, `check_file.py --async false`) compares the
  **async-false** recording, the mode of the oracle's `steps.jsonl`; the macro census (part 1e)
  reads it too, because only there are the macro calls recorded (6.3);
- **G-S** (the second corpus against the toolchain's `.olean` files) compares with **async true**,
  the mode of `lean -o` and of the shipped library; `check_file.py --async true` checks the
  async-true recording, and its constants equal plain `lean -o` (measured 2026-12-07 on the 15
  fixtures without intended errors, `lean -R DIR FILE -o FILE.olean`, then `libraryprobe hash
  --import <stem>` and `check_const_hash.py` with the Init names and the file's own excluded
  constants as the excluded set: every constant equal at full strength, names and hashes; the three
  fixtures with intended errors write no `.olean`).
`check_file.py` refuses a file whose `elabAsync` is not the requested mode before comparing anything.

Measured differences between the modes (the 18 fixtures, `gate/file/async-false` against
`gate/file/async-true`; both recordings are byte-identical across two runs each):
- **auxiliary proof names**: `._proof_N` (false) against `._proof_1_N` (true) (s04 `or_cases_plain`,
  s05, s09, s10, s12, s16 `double_eq`, s17); the same scheme gives `_simp_N` against `_simp_1_N`
  (part 1g);
- **matcher names**: `.match_1` against `.match_1_1` (s01 `and_swap_term`, s02 `or_comm_match`,
  `pred_le_match`), with the values that refer to them;
- **order**: in async true the theorem comes before the equation lemmas realized for it (s15
  command 5 `sumList_append`, s16 commands 4 and 14), so `constants` and the export lines differ in
  order, not in content;
- **binder names of derived instances**: e.g. `instReprColor.repr` and its matcher (s16) differ in
  binder names only (`check_const_hash.py`: `binder_names_only`) between the async-false export and
  `lean -o`;
- **hygiene**: s16 command 6 reaches `max_macro_scope` 17 (false) against 13 (true);
- `pp`, `tables` and `macroCalls` follow from the above (the last is null in async true).
The totals agree in both modes: 18 files, 127 command records (114 + 13 `eoi`), 217 constants
(186 + 31 of s18), 214 export declarations (183 + 31), 9 messages.

Timings are not recorded in the files (they would make two runs differ); `librarydump file` prints
them on its `FILE` stdout line.

### 6.1 `<stem>.export.ndjson`
lean4export 3.1.0 records (section 2) of the constants the file adds, in command order, through
the same port of `LeanExport.dumpConstant` as the library dump (`LD/Basic.lean` `dumpConstantE`,
with `skipImported`), with three differences from LeanExport:
- **expressions are shared by `Expr.equal`** (section 2.3, the library dump's pool). LeanExport's
  pool shares by `BEq Expr` = `Expr.eqv`, which ignores binder names and binder info, so two terms
  that differ only there would get one index;
- a constant of an imported module is not written: references to it are `in` name records only,
  to be resolved by name against the library dump (no `natVal`/`strVal` dependency records either);
  the layered library dump's `skipBelow` (section 3) is the same rule;
- excluded constants (section 3: unsafe, partial) are not written; `commands.jsonl` lists
  them with the reason.
Index spaces start at 0 in every file (`in` 0 = anonymous, `il` 0 = zero, `ie` from 0); they are
not the library dump's indices.

### 6.2 `<stem>.commands.jsonl`
One `{"rec":"command",…}` per command snapshot (the final `eoi` included), then one
`{"rec":"summary",…}`. Command fields:
- `cmd` (0-based), `kind` (name key of the syntax kind), `range` `[pos, tailPos]` bytes;
- `mainModule` (name key);
- `quotText` (the trimmed command text `elabCommandTopLevel` hashes), `quotHint` (`hash` of it,
  decimal `UInt64`), `quotHintIndices` (`text`: its `UInt32` start index of the context probe of
  `withInitQuotContext`, `Lean/Elab/Command.lean:894`; `declIdArray`: the same for the `Array Name`
  of the command's `declId`s, `MutualDef.lean:1575`; `declIds`: each id with the index of its
  `Name` hash, `Declaration.lean:172`), `quotContextsAdded` (name keys of the contexts this command
  added to `usedQuotCtxts`), `nextMacroScope` `[before, after]` (the command state's counter;
  `withInitQuotContext` resets it to `firstFrontendMacroScope + 1` for the command and restores it
  in `finally`, so it is `[2, 2]` for every top-level command; the informative per-command figure
  is `hygiene.max_macro_scope`). Measured on the 17 yardstick files: of 236 added contexts, 228 are
  `mainModule.num h |>.str "_hygCtx"` with `h` one of the three `quotHintIndices` (probe offset 0),
  5 come from declaration names the elaborator generates (`_example`; derived instance names such
  as `instReprPoint`), 3 (deriving-generated helpers of `s16_structures`) are not explained by
  these hints;
- `hygiene`: over the names of the added constants (names, level parameters, binder names,
  constants used): `hygienic_names`, `max_macro_scope`, `contexts` (the `ctx` of
  `extractMacroScopes`);
- `constants`: `{name: in-index in the export, text: name key, kind, excluded: reason|null}` in
  `getLocalConstantInfos` order; `exportLines` `[first, end)` line numbers of the export records
  written for this command;
- `tables`: `{table, record}` for every table record (section 4, all tables plus the registered
  simp and simproc sets) the command added, computed over `mkModuleData env .private` entries
  (what `lean -o` writes for a non-module file) as a multiset difference to the previous command;
  `record` has no `pos` field (a later entry can shift positions); its name fields are in-indices
  of this file's export;
- `messages`: `{phase: parse|elab, severity, pos, endPos (line, column, byte), keepFullRange, text}`
  (linters included);
- `macroExpansions`: `{via, kind, range, original, decl, expansionOk}`: `via` `macroExpansionInfo`
  (terms and commands; `decl` is what `expandMacroImpl?` picks, `null` when no macro of the kind
  applies) or `tacticInfo` (a tactic macro: a `TacticInfo` whose `elaborator` is a
  `macroAttribute` entry of its kind; tactic macros record no `MacroExpansionInfo`); `decl` =
  `{name, inEnv, module}` (`inEnv` false: a `builtin_macro`);
- `pp`: `{name, signature, type}` (`ppSignature`, `ppExpr` of the type) per added constant;
- `macroCalls` (async false; `null` in async true or with `--macro-calls false`): every call of a
  macro whose syntax lies in the command's range, in call order (6.3);
- `macroExpansionsWithoutCall`: the number of this command's `macroExpansions` that no call matches
  (an expansion an elaborator records itself, `decl` null, or a macro the file declares).
Summary fields: `file`, `mainModule`, `lean`, `options`, `elabAsync`, `macroCallsRecorded`,
`macroEntriesWrapped` (`{table, scoped}`), `macroCalls`, `macroCallsUnattributed` (calls in no
command's range; 0 on the fixtures), `macroExpansionsWithoutCall`, `commands`,
`constantsPerCommandSum`, `excluded`, `moduleDataConstants` and `moduleDataConstantNames` (the file
total from the final `mkModuleData env .private`, independent of the per-command differences),
`headerMessages`. No time field (see above).

### 6.3 The macro calls (gatekeeper GK-7, `LD/MacroCalls.lean`)
The info tree loses the macro expansions of alternatives that Lean undoes (`first`, `<;>`, `try`,
a later macro rule replacing an earlier one: `SavedState.restore (restoreInfo := true)`,
`Lean/Elab/Tactic/Basic.lean:229-258`). So in async false, after the header, every
`macroAttribute` entry of the environment (every scope level and every scoped entry; the builtin
macros are in the same table) gets a value that runs the original macro and appends one record;
the result is returned unchanged (`--macro-calls false` runs without it; the transparency check:
every other field of all 18 recordings is equal with and without, and the export files are byte-identical). Recording stops before
the post-hoc pass that collects `macroExpansions`. One call:
`{decl: {name, inEnv, builtin, module}, kind, range, original, status, inInfoTree}`: `status` `ok`,
`unsupported` (the macro declined with `Macro.Exception.unsupportedSyntax`) or `error`;
`inInfoTree` true when a `macroExpansions` entry of the command has the same kind, declaration and
range (matched as a multiset). An `ok` call with `inInfoTree` false is an expansion Lean undid.
A second route checks the records: `gates/run_macro_trace.sh` runs plain `lean` with
`trace.Elab.step` (the trace survives backtracking) and `gates/macro_trace_check.py` shows that
every macro kind the trace sees expanding in a command is among the kinds of that command's census
rows.

## 7. `librarydump hash-vectors` (part 1c, gate G-2)
A TSV, `kind<TAB>input<TAB>value`, sorted (UTF-8 byte order), unique; `input` is JSON text,
`value` decimal. One `import Init` + `import Std` environment (`importModules #[Std]`, a `prelude` importer, misses
171 Init modules such as `Init.WFComputable`; a file's `import Std` imports Init first). Kinds and the functions: see the header of `LD/Hash.lean`;
`gates/check_hash.py` holds an independent port of `String.hash` (MurmurHash64A, seed 11,
`src/runtime/hash.cpp:15-59`, `object.cpp:2599-2603`), `mixHash` (`lean.h:2415-2423`),
`mixHash32` (`lean.h:2425-2432`), `Literal.natHash` (`lean.h:1889`, `mpz.cpp:22-34`) and
`Name.hash` (`Init/Prelude.lean:4910-4917`).

**Id kinds** (wave E1, step S2; design `e1-kernel-design.DECISION.md` K1.c and K1.h). Over the id
names: 1,000 names of the library list (sorted by name key, the name at position
`⌊i · size / 1000⌋`, `i < 1000`) and 24 edge names (`LD/Hash.lean` `idEdgeNames`: anonymous, `_uniq`,
`_uniq.<i>` for 16 indices up to 2^80, a macro-scoped, a private and three non-ASCII or empty
components); input = the name's key; each id name also has a `name` row. Values are decimal:

| kind | Lean value | form (checked by `gates/check_export_names.py ids`) |
|---|---|---|
| `fvar_id`, `mvar_id`, `lmvar_id` | `hash (FVarId.mk n)`, `hash (MVarId.mk n)`, `hash (LMVarId.mk n)` | `mixHash 0 (Name.hash n)` (derived `Hashable`, `Lean/Elab/Deriving/Hashable.lean:41-55`) |
| `expr_fvar`, `expr_mvar` | `Expr.hash (.fvar ⟨n⟩)`, `Expr.hash (.mvar ⟨n⟩)` | `(mixHash 13 id) mod 2^32`, `(mixHash 17 id) mod 2^32` (`Lean/Expr.lean:486-487`) |
| `level_mvar` | `Level.hash (.mvar ⟨n⟩)` | `(mixHash 2237 id) mod 2^32` (`Lean/Level.lean:100`) |
| `expr_sort_lmvar` | `Expr.hash (.sort (.mvar ⟨n⟩))` | `(mixHash 11 (level_mvar)) mod 2^32` |
| `expr_fvar_data`, `expr_mvar_data`, `level_mvar_data`, `expr_sort_lmvar_data` | the whole data word (`Expr.data`, `Level.data`, `UInt64`) | hash in bits 0-31; `hasFVar` bit 40, `hasExprMVar` bit 41, `Level` `hasMVar` bit 32, `hasLevelMVar` bit 42; depth and range 0 |

`hash-vectors --ids-only` writes only these rows and the `name` rows of the id names (12,288 rows:
1,024 names, 11 kinds); without the flag the full file holds them too. Corpus:
`elab-core/gate/hash/ids/ids.run1.tsv` (two runs byte-identical).

## 8. `librarydump pp` (part 1c)
One JSON line per input name, in input order: `name` (key), `kind`, `signature`, `type`, `value`
(with `--values`, definitions and theorems), or `error`.

## 9. `librarydump premise` (part 1g)
Writes `premise.<M>.json` (summary), `premise.<M>.tsv` (per constant and level: equal by
`Expr.equal`, equal only up to `Expr.eqv`, different, only on one side), `premise.<M>.extensions.tsv`
(entry counts per extension and level) and `olean/<M>.olean{,.server,.private}` (the module
written by `writeModule`, as `lean -o` does), and prints `PREMISE` with both levels' counts.

## 10. The structural hash of a constant (gate CONST-HASH, gatekeeper GK-2)

One hash function, computed three times independently: by `libraryprobe hash` from a fresh Lean
environment (`probe/Probe.lean` namespace `LP.H`, taken from the verifier's `vprobe`), by
`gates/check_const_hash.py` from an export file, and by `oxilean-library` (`src/hash.rs`) from the
cache's parsed records. With `mix(h, x) = let h' = (h xor x) * 0x100000001b3 mod 2^64 in h' xor
(h' >> 29)`, `mixs(tag, xs) = foldl mix tag xs` and `hstr(s)` = 64-bit FNV-1a over the UTF-8 bytes:

- names: anonymous `1`; `str p s` = `mixs(2, [p, hstr s])`; `num p i` = `mixs(3, [p, i])`;
- levels: zero `11`; `succ` 12, `max` 13, `imax` 14, `param n` = `mixs(15, [n])`;
- expressions, each at three strengths `full` / `nn` (binder names replaced by 0) / `nnbi` (binder
  names and binder infos replaced by 0): `bvar` 21, `sort` 22, `const n us` 23 (`[n] ++ us`),
  `app` 24, `lam` 25 and `forallE` 26 (`[name, type, body, binderInfo]`, binder info 0–3 in
  `default implicit strictImplicit instImplicit` order), `letE` 27 (`[name, type, value, body,
  nondep]`), Nat literal 28 (`[hstr decimal]`), string literal 29 (`[hstr s]`), `mdata` 30
  (`[mixs(40, [mixs(41, [hstr key, hstr value-text]) …]), e]`), `proj` 31 (`[typeName, idx, e]`);
- a constant: kind, level parameters `mixs(50, names)`, type, value (0 when none) and "rest":
  defn `mixs(60, [hints, safety, mixs(61, all)])` (hints: opaque 1, abbrev 2, regular h
  `mixs(3, [h])`; safety unsafe 0 safe 1 partial 2), thm `mixs(62, [all])`, opaque `mixs(63,
  [isUnsafe, all])`, axiom `mixs(64, [isUnsafe])`, quot `mixs(65, [kind])` (type ctor lift ind =
  0–3), induct 66 (`numParams numIndices all ctors numNested isRec isUnsafe isReflexive`), ctor 67
  (`induct cidx numParams numFields isUnsafe`), rec 68 (`all numParams numIndices numMotives
  numMinors mixs(69, rules) k isUnsafe`, a rule `mixs(70, [ctor, nfields, rhs])`).

The probe's file (`const-hash/<level>.tsv`): name hash, kind, level parameters, then type, value,
rest at `full`, `nn`, `nnbi`, then Lean's rendering of the name; hex numbers. A difference is
classified by the weakest strength at which it shows (`binder_names_only`, `binder_info`,
`structure`).

A layered dump's hash gate (`check_const_hash.py --base-hash … --copies …`) puts every constant of
the canonical environment (the probe run with `--base-root`) into exactly one class, written before
the dump by `gates/expected_layering.py` from the two probes' files alone: **own** (the export holds
it with equal hashes), **excluded**, **base_same** (a base's constant whose probe line equals the
base gate's line), **base_replaced** (a base's constant whose line differs from the base's and equals
the hash of an own `constant_copy` row with `envCopy` true); the residual must be 0. Std: private
122,321 = 52,456 + 1,117 + 68,747 + 1; exported and server 98,091 = 42,837 + 888 + 54,365 + 1; the
replaced constant is `Nat.repeat.eq_def`.

## 11. `librarydump export-names` (wave E1, step S2; gate G12-DUMP)

`librarydump export-names --names FILE --import MODULE [--import MODULE]… [--level private|exported] --out DIR`
writes `DIR/export.ndjson`: a lean4export 3.1.0 file (section 2) of the constants named in FILE (one
name key per line, in that order) and all their dependencies, through `dumpConstantE` and the exact
pool (sections 2.3 and 3: an inductive block as types, constructors and the recursors of
LeanExport's `recursorMap`, so a nested block's auxiliary recursors `rec_1` … `rec_<numNested>` come
with it; the `Quot` package after `Eq`; excluded constants skipped). The file is self-contained (no
base: the dependencies in `Init` and `Lean` are written too). `DIR/names.txt` is the input list as
read. A listed name that the environment lacks or that is excluded stops the run (exit 3, nothing
written). Default level `private` (a non-module file's `import`); at `exported`, LeanExport's
`--ignore-missing` is set as in the dump's exported level.

Corpus `elab-core/nested-params/` (Lean's 16 nested inductive blocks with parameters, `names.txt`
from the census `census.tsv`, `--import Lean`, private level, 2,484 modules): `run1/export.ndjson`
(957 constants: induct 134, ctor 299, rec 180, def 282, thm 62; 27,361 lines), `run2/` (byte-identical),
`lean-hash.private.tsv` (`libraryprobe hash --import Lean`, 224,589 constants). Gate
(`gates/check_export_names.py nested`): the nested blocks with parameters in the records are the
census's 16 blocks with 19 types and 63 recursors (= types + numNested), each with the auxiliary
recursors `rec_1` … `rec_<numNested>` of its first type; CONST-HASH (section 10) equal for every
exported constant (Lean's constants that a name list leaves out are not compared); the two runs
byte-identical. The only mutual block of the closure is `Lean.Compiler.LCNF.Alt` (4 types).

## 12. `librarydump mdata-syntax` (wave E1, step S2; source of gate G-MDATA-SYNTAX)

`librarydump mdata-syntax --root R [--base DIR]… --out FILE`: the dump's private environment
(`importModules #[B…, R]`, the bases' module lists checked as the prefix, exit 7 otherwise), the
dump's declaration list (`constantList`: `env.find?`'s copy of every not excluded constant of an own
module) and each own module's copy of a name with several rows (the `constant_copy` table); every
`mdata` node of their types, values and recursor rule right-hand sides (each distinct subterm once).
One line per DISTINCT `DataValue.ofSyntax` value, sorted by `repr` (UTF-8 byte order):

`{"repr":R,"syntax":S}` where `R` is `reprStr` of the `DataValue`, the exact text the `mdata`
record of the dump holds (section 2.3, `kvMapJson`), so a reader finds a record's value by its text,
and `S` the tree (objects written by `Json.compress`: keys sorted, no spaces, strings escaped as
Lean's `Json.compress` does, non-ASCII characters as they are):

| value | JSON |
|---|---|
| `Syntax.missing` | `{"missing":{}}` |
| `Syntax.node info kind args` | `{"node":{"args":[S…],"info":I,"kind":N}}` |
| `Syntax.atom info val` | `{"atom":{"info":I,"val":"…"}}` |
| `Syntax.ident info rawVal val pre` | `{"ident":{"info":I,"preresolved":[P…],"rawVal":"…","val":N}}`; `rawVal` = the substring's content (`Repr Substring.Raw` prints only that, `Init/Data/Repr.lean:410-411`) |
| `SourceInfo.original leading pos trailing endPos` | `{"original":{"endPos":n,"leading":"…","pos":n,"trailing":"…"}}` (contents; `byteIdx`) |
| `SourceInfo.synthetic pos endPos canonical` | `{"synthetic":{"canonical":b,"endPos":n,"pos":n}}` |
| `SourceInfo.none` | `{"none":{}}` |
| `Preresolved.namespace ns`, `.decl n fields` | `{"namespace":N}`, `{"decl":{"fields":["…"…],"name":N}}` |
| a name `N` | the JSON array of its components (strings, numbers), anonymous `[]` |

Corpus `elab-core/mdata-syntax/`: `Init.run1.jsonl` 152 values, `Std.run1.jsonl` (`--root Std --base
<Init dump>`) 134 values, each run twice byte-identical; `expected/<L>.texts.jsonl` and
`.summary.tsv` are the distinct `ofSyntax` texts of the records, written before the probe ran
(`gates/check_export_names.py mdata-expected`; records holding one: Init 345, Std 326; the extra
pools hold none). The gate (`check_export_names.py mdata`) checks the count and the keys against
them and parses every `repr` text with an independent parser of Lean's derived `Repr` (second
route): all 286 trees equal. Measured content: every `SourceInfo` is `synthetic` (Init 150 values
with a canonical one, 7 with a non-canonical one; Std 134 canonical) or `none`; NO value has
`SourceInfo.original`, a non-empty `preresolved` list or `Syntax.missing`.

## 13. The edge file (wave E1, step S2)

`gates/edge/Edge.lean`, dumped with `librarydump file --async false` (section 6): inductive
declarations Init and Std do not have, for the recursor port's gates (design G11.b class 1,
G11-ISPROP, G11-MUTUAL). Corpus `elab-core/edge/run1/` (`Edge.export.ndjson`, `Edge.commands.jsonl`;
`run2/` byte-identical; `source-Edge.lean` the source as dumped; `summary.summary.tsv` from
`gates/check_export_names.py edge`). Recorded: 17 commands, 133 constants (1 excluded:
`EdgeForest.ctorIdx._impl`, unsafe), one command refused (`EdgeImaxDef`: "too many explicit universe
levels for `EdgeImaxSort`", kept as recorded). What real Lean did:
- `Sort (imax u 0)` and `Sort (max 0 0)` written as a result sort or a definition's value are
  normalized by the elaborator to `Sort 0` (the records of `EdgeImax`, `EdgeMax00` end in `Sort 0`; the
  values of `EdgeImaxSort`, `EdgeMaxSort` are `Sort 0`, and `EdgeImaxSort` lost its universe);
- `EdgeImaxDef2 : EdgeImaxSort2.{u, 0}` with `EdgeImaxSort2.{a, b} := Sort (imax a b)`: the kernel meets
  `imax u 0` only after unfolding and instantiating; Lean's recursor has `k = true` (an inductive
  predicate);
- types that reach their sort only through a definition: `EdgeMaxDef`, `EdgeDefSort` (`:= Prop`, two
  constructors, recursor into `Prop` only) and `EdgeDefPi` (`:= Nat → Prop`, indexed);
- mutual blocks: `EdgeEven`/`EdgeOdd` (Prop, indexed) with its `.below` block, `EdgeTree`/`EdgeForest`
  (`Type u`, one parameter); a nested block with a parameter: `EdgeRose` (`rec`, `rec_1`).
The export refers to Init's constants by name (section 6.1); a replay reads Init's dump first.
