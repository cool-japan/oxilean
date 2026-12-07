/-
LD.Basic: the shared index space with LeanExport, JSON helpers, and typed access to the module
entries of Lean's environment extensions.

Every name, level and expression a table record refers to is an index into the export's pools
(`in`, `il`, `ie` records of lean4export format 3.1.0, `LeanExport/Basic.lean`). The tables are
written after the export by the same process, on the same `LeanExport.State`; a name or expression
that the export did not need gets its pool record in the level's `.extra.ndjson` file, with the
index numbering continuing from the export.
-/
import LeanExport.Basic
open Lean

namespace LD

/-- Table records collected in memory: table name ↦ lines, in the order they were produced. -/
structure TabState where
  tables : Std.HashMap String (Array String) := {}
  order : Array String := #[]
  /-- The expression pool (plan D12, gatekeeper GK-1): an expression's index is keyed by the text
  of the record it writes (its children's indices, binder name, binder info, `mdata` text, `nondep`,
  literal), so two expressions share one record exactly when they write the same record. This is
  `Expr.equal` sharing (`src/kernel/expr_eq_fn.cpp`: binder names, binder infos, `mdata` data and
  `nondep` compared), and finer only where two `mdata` `Syntax` values are `structEq` but print
  differently (their positions). `LeanExport`'s own pool (`visitedExprs`, `BEq Expr` = `Expr.eqv`)
  is not used: it ignores binder names and binder infos. -/
  exprKeys : Std.HashMap String Nat := {}
  /-- Pointer memo of the pool (the expression is held in the value, so its address cannot be
  reused while the memo lives). -/
  exprPtrs : Std.HashMap USize (Expr × Nat) := {}
  /-- `file` mode: constants of an imported module are not written (referred to by name). -/
  skipImported : Bool := false
  /-- Layered library dump (`--base`): the number of modules of the bases, which are the first
  modules of the environment. A constant whose module (`getModuleIdxFor?`, the first module that
  has it) is below this index belongs to a base and is not written (referred to by name); the same
  rule as `skipImported` with the bases' modules in the place of the imported ones. 0: no base. -/
  skipBelow : Nat := 0

abbrev M := StateT TabState LeanExport.M

/-- Append one record (a JSON object, compressed) to `table`. -/
def emit (table : String) (fields : List (String × Json)) : M Unit :=
  modify fun s =>
    let line := (Json.mkObj fields).compress
    match s.tables[table]? with
    | some ls => { s with tables := s.tables.insert table (ls.push line) }
    | none => { s with tables := s.tables.insert table #[line], order := s.order.push table }

/-- Make sure `table` exists (so that an empty table still gets its file). -/
def declareTable (table : String) : M Unit :=
  modify fun s => if s.tables.contains table then s
    else { s with tables := s.tables.insert table #[], order := s.order.push table }

/-- The pool index of a name, writing its `in` record (and those of its prefixes) to the current
standard output when it is new. A port of the private `LeanExport.dumpName`
(`LeanExport/Basic.lean`, `dumpName` through `getIdx`): the same record shape, the same index rule
(the index is the size of `visitedNames` after the prefixes were added), on the same state. -/
partial def nameIdx (n : Name) : M Nat := do
  if let some i := (← getThe LeanExport.State).visitedNames[n]? then return i
  let rec_ ← match n with
    | .anonymous => return 0
    | .str p s => pure (Json.mkObj [("str", Json.mkObj [("pre", toJson (← nameIdx p)), ("str", Json.str s)])])
    | .num p i => pure (Json.mkObj [("num", Json.mkObj [("pre", toJson (← nameIdx p)), ("i", toJson i)])])
  let idx := (← getThe LeanExport.State).visitedNames.size
  IO.println (rec_.setObjVal! "in" (toJson idx)).compress
  modifyThe LeanExport.State fun st => { st with visitedNames := st.visitedNames.insert n idx }
  return idx

def binderInfoStr : BinderInfo → String
  | .default => "default"
  | .implicit => "implicit"
  | .strictImplicit => "strictImplicit"
  | .instImplicit => "instImplicit"

/-- The pool index of a level: a port of the private `LeanExport.dumpLevel`
(`LeanExport/Basic.lean`): the same record shape and index rule, on the same state. -/
partial def levelIdx (l : Level) : M Nat := do
  if let some i := (← getThe LeanExport.State).visitedLevels[l]? then return i
  let rec_ ← match l with
    | .zero => return 0
    | .mvar _ => throw (IO.userError "cannot export a level metavariable")
    | .succ l => pure (Json.mkObj [("succ", toJson (← levelIdx l))])
    | .max a b => pure (Json.mkObj [("max", Json.arr #[toJson (← levelIdx a), toJson (← levelIdx b)])])
    | .imax a b => pure (Json.mkObj [("imax", Json.arr #[toJson (← levelIdx a), toJson (← levelIdx b)])])
    | .param n => pure (Json.mkObj [("param", toJson (← nameIdx n))])
  let idx := (← getThe LeanExport.State).visitedLevels.size
  IO.println (rec_.setObjVal! "il" (toJson idx)).compress
  modifyThe LeanExport.State fun st => { st with visitedLevels := st.visitedLevels.insert l idx }
  return idx

/-- `KVMap.toJson` of `LeanExport/Basic.lean` (private there): key text ↦ `reprStr` of the value. -/
def kvMapJson (kvs : KVMap) : Json :=
  Json.mkObj <| kvs.entries.map (fun (k, v) => (k.toString, Json.str (reprStr v)))

/-- `DefinitionSafety` etc. as LeanExport writes them (`LeanExport/Basic.lean`, `toJson`s). -/
def hintsJson : ReducibilityHints → Json
  | .opaque => Json.str "opaque"
  | .abbrev => Json.str "abbrev"
  | .regular n => Json.mkObj [("regular", toJson n.toNat)]

def safetyJson : DefinitionSafety → Json
  | .unsafe => Json.str "unsafe" | .safe => Json.str "safe" | .partial => Json.str "partial"

def quotKindJson : QuotKind → Json
  | .type => Json.str "type" | .ctor => Json.str "ctor" | .lift => Json.str "lift" | .ind => Json.str "ind"

def kindStr : ConstantInfo → String
  | .axiomInfo _ => "axiom" | .defnInfo _ => "defn" | .thmInfo _ => "thm" | .opaqueInfo _ => "opaque"
  | .quotInfo _ => "quot" | .inductInfo _ => "induct" | .ctorInfo _ => "ctor" | .recInfo _ => "rec"

/-- Why a constant is left out of the export (plan D7), or `none`: every constant that is not
`safe`. `isUnsafe` (`Lean/Declaration.lean`, `ConstantInfo.isUnsafe`), or a definition of safety
`partial` (`ConstantInfo.isPartial`, `Lean/Declaration.lean:439`; these are the compiler's
`_unsafe_rec` auxiliaries of `partial def`, `Lean/Compiler/Old.lean:51`, but the rule reads the
safety field, not the name: gatekeeper GK-14). -/
def exclusion (ci : ConstantInfo) : Option String :=
  if ci.isUnsafe then some "isUnsafe"
  else if ci.isPartial then some "partial"
  else none

/-- `dumpUparams` of `LeanExport/Basic.lean`: the parameter names, and their levels in the pool. -/
def uparams (ps : List Name) : M Json := do
  let ns ← ps.mapM nameIdx
  for p in ps do let _ ← levelIdx (.param p)
  return toJson ns

def names (ns : List Name) : M Json := return toJson (← ns.mapM nameIdx)

def declOut (fields : List (String × Json)) : M Unit := IO.println (Json.mkObj fields).compress

/-- The recursors of the current module whose `all` names `ind` (the `recursorMap` of
`LeanExport.initState`, restricted to the module's own constants; `file` mode). -/
def localRecursors (env : Environment) (ind : Name) : NameSet :=
  env.constants.map₂.foldl (init := {}) fun s n ci =>
    match ci with
    | .recInfo v => if v.all.contains ind then s.insert n else s
    | _ => s

mutual

/-- The pool index of an expression: a port of `LeanExport.dumpExprAux` (`LeanExport/Basic.lean`;
the same record shapes, `mdata` written as it is, children first, indices numbered in the order
the records are written, the literal dependencies `dumpNatDeps` / `dumpStrDeps` at the first
literal) whose pool is keyed by the record (see `TabState.exprKeys`). -/
partial def exprIdx (e : Expr) : M Nat := do
  let p := unsafe ptrAddrUnsafe e
  if let some (_, i) := (← get).exprPtrs[p]? then return i
  let rec_ : Json ← match e with
    | .fvar .. | .mvar .. => throw (IO.userError "cannot export free variables or metavariables")
    | .mdata a e' => pure (Json.mkObj [("mdata", Json.mkObj [("data", kvMapJson a), ("expr", toJson (← exprIdx e'))])])
    | .bvar i => pure (Json.mkObj [("bvar", toJson i)])
    | .lit (.natVal i) => do
      natDeps
      pure (Json.mkObj [("natVal", Json.str s!"{i}")])
    | .lit (.strVal s) => do
      strDeps
      pure (Json.mkObj [("strVal", Json.str s)])
    | .sort l => pure (Json.mkObj [("sort", toJson (← levelIdx l))])
    | .const n us => do
      let ni ← nameIdx n
      let ls ← us.mapM levelIdx
      pure (Json.mkObj [("const", Json.mkObj [("name", toJson ni), ("us", toJson ls)])])
    | .app f a => do
      let fi ← exprIdx f
      let ai ← exprIdx a
      pure (Json.mkObj [("app", Json.mkObj [("fn", toJson fi), ("arg", toJson ai)])])
    | .lam n d b bi => do
      let ni ← nameIdx n
      let di ← exprIdx d
      let bj ← exprIdx b
      pure (Json.mkObj [("lam", Json.mkObj [("name", toJson ni), ("type", toJson di), ("body", toJson bj),
        ("binderInfo", Json.str (binderInfoStr bi))])])
    | .forallE n d b bi => do
      let ni ← nameIdx n
      let di ← exprIdx d
      let bj ← exprIdx b
      pure (Json.mkObj [("forallE", Json.mkObj [("name", toJson ni), ("type", toJson di), ("body", toJson bj),
        ("binderInfo", Json.str (binderInfoStr bi))])])
    | .letE n d v b nondep => do
      let ni ← nameIdx n
      let di ← exprIdx d
      let vi ← exprIdx v
      let bj ← exprIdx b
      pure (Json.mkObj [("letE", Json.mkObj [("name", toJson ni), ("type", toJson di), ("value", toJson vi),
        ("body", toJson bj), ("nondep", toJson nondep)])])
    | .proj s i x => do
      let si ← nameIdx s
      let xi ← exprIdx x
      pure (Json.mkObj [("proj", Json.mkObj [("typeName", toJson si), ("idx", toJson i), ("struct", toJson xi)])])
  let key := rec_.compress
  let idx ← match (← get).exprKeys[key]? with
    | some i => pure i
    | none => do
      let i := (← get).exprKeys.size
      IO.println (rec_.setObjVal! "ie" (toJson i)).compress
      modify fun s => { s with exprKeys := s.exprKeys.insert key i }
      pure i
  modify fun s => { s with exprPtrs := s.exprPtrs.insert p (e, idx) }
  return idx

/-- `dumpNatDeps` of `LeanExport.dumpExprAux`: the first `natVal` writes `Nat`. -/
partial def natDeps : M Unit := do
  if !(← getThe LeanExport.State).visitedConstants.contains ``Nat &&
      ((← readThe LeanExport.Context).env.find? ``Nat).isSome then
    dumpConstantE ``Nat

/-- `dumpStrDeps` of `LeanExport.dumpExprAux`: the first `strVal` writes `Char.ofNat` and
`String.ofList`. -/
partial def strDeps : M Unit := do
  for c in [``Char.ofNat, ``String.ofList] do
    if !(← getThe LeanExport.State).visitedConstants.contains c &&
        ((← readThe LeanExport.Context).env.find? c).isSome then
      dumpConstantE c

/-- A port of `LeanExport.dumpConstant` (`LeanExport/Basic.lean`): the same records in the same
order (dependencies first; an inductive block as types, constructors, recursors, with the
recursors of `recursorMap` in `NameSet` order; the whole `Quot` package after `Eq`; a missing
constant skipped under `--ignore-missing`), with these differences, stated in `RECORDS.md`: the
pool is `exprIdx`'s (keyed by the record, not `Expr.eqv`); the excluded constants (`exclusion`:
not `safe`) are skipped where LeanExport skips `isUnsafe` ones; a missing constant without
`--ignore-missing` is an error (LeanExport panics and goes on); in the `file` mode a constant of an
imported module is not written and the recursors are the module's own (`localRecursors`); in a
layered library dump (`skipBelow`) a constant of a base's module is not written. -/
partial def dumpConstantE (c : Name) : M Unit := do
  let env := (← readThe LeanExport.Context).env
  let some ci := env.find? c
    | if (← getThe LeanExport.State).ignoreMissing then return
      else throw (IO.userError s!"constant {c} not found in the environment")
  if (← get).skipImported && (env.getModuleIdxFor? c).isSome then return
  if (← get).skipBelow > 0 then
    if let some mi := env.getModuleIdxFor? c then
      if mi.toNat < (← get).skipBelow then return
  if (exclusion ci).isSome || (← getThe LeanExport.State).visitedConstants.contains c then return
  modifyThe LeanExport.State fun st => { st with visitedConstants := st.visitedConstants.insert c }
  let deps (e : Expr) : M Unit := do for d in e.getUsedConstants do dumpConstantE d
  match ci with
  | .axiomInfo v =>
    deps v.type
    declOut [("axiom", Json.mkObj [("name", ← toJson <$> nameIdx v.name), ("levelParams", ← uparams v.levelParams),
      ("type", toJson (← exprIdx v.type)), ("isUnsafe", toJson v.isUnsafe)])]
  | .defnInfo v =>
    deps v.type; deps v.value
    declOut [("def", Json.mkObj [("name", ← toJson <$> nameIdx v.name), ("levelParams", ← uparams v.levelParams),
      ("type", toJson (← exprIdx v.type)), ("value", toJson (← exprIdx v.value)), ("hints", hintsJson v.hints),
      ("safety", safetyJson v.safety), ("all", ← names v.all)])]
  | .opaqueInfo v =>
    deps v.type; deps v.value
    declOut [("opaque", Json.mkObj [("name", ← toJson <$> nameIdx v.name), ("levelParams", ← uparams v.levelParams),
      ("type", toJson (← exprIdx v.type)), ("value", toJson (← exprIdx v.value)), ("all", ← names v.all),
      ("isUnsafe", toJson v.isUnsafe)])]
  | .thmInfo v =>
    deps v.type; deps v.value
    declOut [("thm", Json.mkObj [("name", ← toJson <$> nameIdx v.name), ("levelParams", ← uparams v.levelParams),
      ("type", toJson (← exprIdx v.type)), ("value", toJson (← exprIdx v.value)), ("all", ← names v.all)])]
  | .quotInfo _ =>
    -- LeanExport: "Always dump full Quot package in the sensible order"
    dumpConstantE ``Eq
    for q in [`Quot, ``Quot.mk, ``Quot.lift, ``Quot.ind] do
      let some (.quotInfo v) := env.find? q
        | if (← getThe LeanExport.State).ignoreMissing then return
          else throw (IO.userError s!"constant {q} not found in the environment")
      modifyThe LeanExport.State fun st => { st with visitedConstants := st.visitedConstants.insert q }
      declOut [("quot", Json.mkObj [("name", ← toJson <$> nameIdx v.name), ("levelParams", ← uparams v.levelParams),
        ("type", toJson (← exprIdx v.type)), ("kind", quotKindJson v.kind)])]
  | .inductInfo base =>
    let mut indVals : Array InductiveVal := #[]
    let mut ctorVals : Array ConstructorVal := #[]
    for indName in base.all do
      let some (.inductInfo val) := env.find? indName | throw (IO.userError s!"{indName} is not an inductive type")
      indVals := indVals.push val
      for ctor in val.ctors do
        let some (.ctorInfo cv) := env.find? ctor | throw (IO.userError s!"{ctor} is not a constructor")
        ctorVals := ctorVals.push cv
      modifyThe LeanExport.State fun st => { st with visitedConstants := st.visitedConstants.insert indName }
      deps val.type
    for cv in ctorVals do
      modifyThe LeanExport.State fun st => { st with visitedConstants := st.visitedConstants.insert cv.name }
      deps cv.type
    let recNames : NameSet ← if (← get).skipImported then pure (localRecursors env base.name)
      else pure (((← getThe LeanExport.State).recursorMap.find? base.name).getD {})
    let mut recVals : Array RecursorVal := #[]
    for r in recNames do
      let some (.recInfo rv) := env.find? r | throw (IO.userError s!"{r} is not a recursor")
      recVals := recVals.push rv
    for rv in recVals do
      modifyThe LeanExport.State fun st => { st with visitedConstants := st.visitedConstants.insert rv.name }
      deps rv.type
    for rv in recVals do
      for rule in rv.rules do deps rule.rhs
    let mut types : Array Json := #[]
    for v in indVals do
      types := types.push (Json.mkObj [("name", ← toJson <$> nameIdx v.name), ("levelParams", ← uparams v.levelParams),
        ("type", toJson (← exprIdx v.type)), ("numParams", toJson v.numParams), ("numIndices", toJson v.numIndices),
        ("all", ← names v.all), ("ctors", ← names v.ctors), ("numNested", toJson v.numNested),
        ("isRec", toJson v.isRec), ("isReflexive", toJson v.isReflexive), ("isUnsafe", toJson v.isUnsafe)])
    let mut ctors : Array Json := #[]
    for v in ctorVals do
      ctors := ctors.push (Json.mkObj [("name", ← toJson <$> nameIdx v.name), ("levelParams", ← uparams v.levelParams),
        ("type", toJson (← exprIdx v.type)), ("induct", ← toJson <$> nameIdx v.induct), ("cidx", toJson v.cidx),
        ("numParams", toJson v.numParams), ("numFields", toJson v.numFields), ("isUnsafe", toJson v.isUnsafe)])
    let mut recs : Array Json := #[]
    for v in recVals do
      -- the fields in LeanExport's evaluation order (`recursorValsJson`): name, level parameters,
      -- type and `all` are written BEFORE the rules' right-hand sides (found by the writer's exact
      -- re-export, gatekeeper GK-1 (c))
      let recName ← toJson <$> nameIdx v.name
      let recLps ← uparams v.levelParams
      let recType := toJson (← exprIdx v.type)
      let recAll ← names v.all
      let mut rules : Array Json := #[]
      for r in v.rules do
        rules := rules.push (Json.mkObj [("ctor", ← toJson <$> nameIdx r.ctor), ("nfields", toJson r.nfields),
          ("rhs", toJson (← exprIdx r.rhs))])
      recs := recs.push (Json.mkObj [("name", recName), ("levelParams", recLps),
        ("type", recType), ("all", recAll), ("numParams", toJson v.numParams),
        ("numIndices", toJson v.numIndices), ("numMotives", toJson v.numMotives), ("numMinors", toJson v.numMinors),
        ("rules", Json.arr rules), ("k", toJson v.k), ("isUnsafe", toJson v.isUnsafe)])
    declOut [("inductive", Json.mkObj [("types", Json.arr types), ("ctors", Json.arr ctors), ("recs", Json.arr recs)])]
  | .ctorInfo v => dumpConstantE v.induct
  | .recInfo v => for ind in v.all do dumpConstantE ind

end

def jn (n : Name) : M Json := return toJson (← nameIdx n)
def jns (ns : Array Name) : M Json := return Json.arr (← ns.mapM jn)
def jnl (ns : List Name) : M Json := jns ns.toArray
def je (e : Expr) : M Json := return toJson (← exprIdx e)
def jopt (f : α → M Json) : Option α → M Json
  | some a => f a
  | none => pure Json.null
def jnat (n : Nat) : Json := toJson n
def jnats (ns : Array Nat) : Json := Json.arr (ns.map toJson)
def jstr (s : String) : Json := Json.str s
def jbool (b : Bool) : Json := Json.bool b

def attrKindStr : AttributeKind → String
  | .global => "global"
  | .local => "local"
  | .scoped => "scoped"

def reducibilityStr : ReducibilityStatus → String
  | .reducible => "reducible"
  | .semireducible => "semireducible"
  | .irreducible => "irreducible"
  | .implicitReducible => "implicitReducible"
  | .instanceReducible => "instanceReducible"

def literalJson : Literal → Json
  | .natVal n => Json.mkObj [("natVal", Json.str (toString n))]
  | .strVal s => Json.mkObj [("strVal", Json.str s)]

/-- A discrimination-tree key (`Lean.Meta.DiscrTree.Key`, `Lean/Meta/DiscrTree/Types.lean:36`). -/
def keyJson : Meta.DiscrTree.Key → M Json
  | .const n a => return Json.mkObj [("const", Json.mkObj [("name", ← jn n), ("arity", jnat a)])]
  | .fvar f a => return Json.mkObj [("fvar", Json.mkObj [("id", ← jn f.name), ("arity", jnat a)])]
  | .lit l => return Json.mkObj [("lit", literalJson l)]
  | .star => return jstr "star"
  | .other => return jstr "other"
  | .arrow => return jstr "arrow"
  | .proj s i a => return Json.mkObj [("proj", Json.mkObj [("struct", ← jn s), ("idx", jnat i), ("arity", jnat a)])]

def keysJson (ks : Array Meta.DiscrTree.Key) : M Json := return Json.arr (← ks.mapM keyJson)

def dataValueJson : DataValue → M Json
  | .ofString s => return Json.mkObj [("string", jstr s)]
  | .ofBool b => return Json.mkObj [("bool", jbool b)]
  | .ofName n => return Json.mkObj [("name", ← jn n)]
  | .ofNat n => return Json.mkObj [("nat", jnat n)]
  | .ofInt i => return Json.mkObj [("int", jstr (toString i))]
  | .ofSyntax s => return Json.mkObj [("syntax", jstr (toString s))]

/-- `scope` fields of an entry of a scoped extension (`Lean.ScopedEnvExtension.Entry`,
`Lean/ScopedEnvExtension.lean:17`). -/
def scopeFields : ScopedEnvExtension.Entry α → M (List (String × Json) × α)
  | .global a => return ([("scope", jstr "global")], a)
  | .scoped ns a => return ([("scope", jstr "scoped"), ("ns", ← jn ns)], a)

/-- `file` mode: the entries of the module being elaborated, per extension name (the
`entries` of `mkModuleData env .private`, `Lean/Environment.lean:2235`). While it is set,
`moduleEntries` returns these instead of an imported module's entries. -/
initialize currentEntriesRef : IO.Ref (Option (Std.HashMap Name (Array EnvExtensionEntry))) ← IO.mkRef none

/-- The `level` argument of `getModuleEntries` (`Lean/Environment.lean:2011-2017`): `.server` reads
the `.olean.server` parts of an environment imported at `.server` (gatekeeper GK-9); the default
reads the loaded part (exported or private). -/
initialize serverEntriesRef : IO.Ref Bool ← IO.mkRef false

/-- The registered persistent extension called `extName` (its `name` field, or the user name of
a private one), with its module entries cast to `α`. The caller names the entry type the
extension's declaration gives (cited at each use). -/
unsafe def moduleEntriesUnsafe (α : Type) (extName : Name) (env : Environment) (i : Nat) : IO (Array α) := do
  let exts ← persistentEnvExtensionsRef.get
  let some ext := exts.find? (fun e => e.name == extName || privateToUserName e.name == extName)
    | throw (IO.userError s!"environment extension {extName} is not registered")
  if let some cur ← currentEntriesRef.get then
    return unsafeCast (cur.getD ext.name #[])
  return unsafeCast (ext.getModuleEntries env i (level := if ← serverEntriesRef.get then .server else .exported))

@[implemented_by moduleEntriesUnsafe]
opaque moduleEntries (α : Type) (extName : Name) (env : Environment) (i : Nat) : IO (Array α)

/-- Whether an extension called `extName` is registered (the census check). -/
def extRegistered (extName : Name) : IO Bool := do
  let exts ← unsafe persistentEnvExtensionsRef.get
  return exts.any (fun e => e.name == extName || privateToUserName e.name == extName)

/-- The pool records of a file written by LeanExport (or by this tool's extra files): rebuild
the names, in index order, from the `in` records. Used by the exported level to refer to the
private export's names. -/
def readExportNames (path : System.FilePath) (init : Array Name := #[.anonymous]) : IO (Array Name) := do
  let h ← IO.FS.Handle.mk path .read
  let mut names : Array Name := init
  repeat
    let line ← h.getLine
    if line.isEmpty then break
    unless line.startsWith "{\"in\"" do continue
    let .ok j := Json.parse line | throw (IO.userError s!"bad pool line: {line}")
    let .ok idx := j.getObjValAs? Nat "in" | throw (IO.userError s!"bad pool line: {line}")
    let n ← match j.getObjVal? "str", j.getObjVal? "num" with
      | .ok s, _ => do
        let .ok p := s.getObjValAs? Nat "pre" | throw (IO.userError s!"bad name: {line}")
        let .ok t := s.getObjValAs? String "str" | throw (IO.userError s!"bad name: {line}")
        pure (Name.str names[p]! t)
      | _, .ok s => do
        let .ok p := s.getObjValAs? Nat "pre" | throw (IO.userError s!"bad name: {line}")
        let .ok k := s.getObjValAs? Nat "i" | throw (IO.userError s!"bad name: {line}")
        pure (Name.num names[p]! k)
      | _, _ => throw (IO.userError s!"bad name: {line}")
    if idx != names.size then throw (IO.userError s!"name index {idx} out of order (expected {names.size})")
    names := names.push n
  return names

def writeLines (path : System.FilePath) (lines : Array String) : IO Unit := do
  if let some d := path.parent then IO.FS.createDirAll d
  let tmp : System.FilePath := path.toString ++ s!".tmp{← IO.Process.getPID}"
  IO.FS.writeFile tmp ("\n".intercalate lines.toList ++ (if lines.isEmpty then "" else "\n"))
  IO.FS.rename tmp path

end LD
