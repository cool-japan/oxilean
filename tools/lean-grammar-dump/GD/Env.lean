/-
GD.Env: dump the grammar of a whole environment (`import Lean`, `import Mathlib`, ...).
-/
import GD.Walk
import GD.Alias
open Lean Meta Elab Command Parser

namespace GD

def writeLines (path : System.FilePath) (lines : Array String) : IO Unit := do
  if let some d := path.parent then IO.FS.createDirAll d
  let tmp : System.FilePath := path.toString ++ s!".tmp{← IO.Process.getPID}"
  IO.FS.writeFile tmp ("\n".intercalate lines.toList ++ (if lines.isEmpty then "" else "\n"))
  IO.FS.rename tmp path

/--
`grammardump builtintokens`: the token table `Lean.Parser.parseHeader` (`Lean/Parser/Module.lean`)
starts from, `getTokenTable (← mkEmptyEnvironment)`. The parser extension's initial state
(`ParserExtension.mkInitial`, `Lean/Parser/Extension.lean`) is `builtinTokenTable`: the tokens of
every builtin parser the module initializers of this process registered. Sorted, one per line.
-/
def dumpBuiltinTokens (out : System.FilePath) : IO Unit := do
  let env ← mkEmptyEnvironment
  let tokens := (Lean.Parser.getTokenTable env).values.qsort (· < ·)
  writeLines out tokens

def readNameSet (path : Option System.FilePath) : IO NameSet := do
  let some p := path | return {}
  let ls ← IO.FS.lines p
  return ls.foldl (init := {}) fun s l =>
    let l := l.trimAscii.toString
    if l.isEmpty then s else s.insert l.toName

def readPrims (path : System.FilePath) : IO NameSet := do
  let ls ← IO.FS.lines path
  return ls.foldl (init := {}) fun s l =>
    let l := (l.splitOn "\t").head!.trimAscii.toString
    if l.isEmpty || l.startsWith "#" then s else s.insert l.toName

/-- Run a `MetaM` action in a fresh command state over `env`. -/
def runMeta (env : Environment) (opts : Options) (x : MetaM α) : IO α := do
  let ctx : Command.Context := {
    fileName := "<grammardump>", fileMap := default, snap? := none, cancelTk? := none }
  let st := Command.mkState env {} opts
  match ← (EIO.toIO' <| ((liftTermElabM x) ctx).run st) with
  | .ok (a, _) => pure a
  | .error e => throw (IO.userError s!"MetaM failed: {← e.toMessageData.toString}")

unsafe def evalDescrUnsafe (env : Environment) (opts : Options) (c : Name) : Except String ParserDescr :=
  env.evalConst ParserDescr opts c (checkMeta := false)

@[implemented_by evalDescrUnsafe]
opaque evalDescr (env : Environment) (opts : Options) (c : Name) : Except String ParserDescr

unsafe def evalParserUnsafe (env : Environment) (opts : Options) (c : Name) : Except String Parser :=
  env.evalConst Parser opts c (checkMeta := false)

@[implemented_by evalParserUnsafe]
opaque evalParser (env : Environment) (opts : Options) (c : Name) : Except String Parser

/-- Parsers that the frontend calls directly, outside every category (dumped as `root` records
plus the usual `def` record). -/
def defaultRoots : Array (Name × String) := #[
  (`Lean.Parser.Module.header,
   "module header: run by Lean.Parser.parseHeader before the first command; its tokens are added to the token table only for that call (Lean.Parser.Module.updateTokens)")]

def behaviorStr : LeadingIdentBehavior → String
  | .default => "default"
  | .symbol => "symbol"
  | .both => "both"

/-- The entries of Lean's namespace extension (`Lean.namespacesExt`, private to its module) that
module `i` of `env` adds: found by name in the registry of persistent extensions. -/
unsafe def moduleNamespacesUnsafe (env : Environment) (i : Nat) : IO (Array Name) := do
  let exts ← persistentEnvExtensionsRef.get
  let some ext := exts.find? (fun e => e.name == `Lean.namespacesExt ||
      -- private in the module system: `_private.Lean.Namespace.0.Lean.namespacesExt`
      (privateToUserName e.name == `Lean.namespacesExt))
    | throw (IO.userError s!"the namespace extension is not registered; candidates: {(exts.map (·.name)).filter (fun n => (toString n).endsWith "amespacesExt")}")
  return unsafeCast (ext.getModuleEntries env i)

@[implemented_by moduleNamespacesUnsafe]
opaque moduleNamespaces (env : Environment) (i : Nat) : IO (Array Name)

/-- One registration of a parser in a category. -/
structure PReg where
  cat : Name
  decl : Name
  leading : Bool
  prio : Nat
  /-- `firstTokens` as stored in the registration (imported entries); `none` for built-ins -/
  storedFt : Option FirstTokens := none
  /-- "builtin" (builtin parser attribute) or "attribute" (dynamic parser attribute) -/
  via : String
  scope : String := "global"
  ns : Name := .anonymous
  /-- module whose .olean holds the registration -/
  regModule : Option Name := none
  /-- v2: position among the entries `regModule` adds (builtin: among its builtin registrations) -/
  regIndex : Option Nat := none
  extra : List (String × Json) := []

unsafe def evalDescrExprUnsafe (e : Expr) : MetaM (Option ParserDescr) := do
  try
    let v ← Meta.evalExpr ParserDescr (mkConst ``Lean.ParserDescr) e
    return some v
  catch _ => return none

@[implemented_by evalDescrExprUnsafe]
opaque evalDescrExpr (e : Expr) : MetaM (Option ParserDescr)

/-- The tree of a `ParserDescr` constant: its expression (`descrExpr`), checked against its value:
expanding the `ref` nodes with the values of the referenced constants must give the value. -/
def descrTree (c : Name) (opts : Options) : WalkM (Json × Option String) := do
  let env ← getEnv
  let ci ← getConstInfo c
  let some v := ci.value? | return (Json.null, some "no value")
  let t ← descrExpr v (fun e => evalDescrExpr e)
  let val ← match evalDescr env opts c with
    | .ok d => descrJson d
    | .error e => return (t, some s!"cannot evaluate: {e}")
  let mut cache : Std.HashMap String Json := {}
  -- expand refs (transitively: an expanded value is already fully inlined)
  let refs := collectRefs t
  for d in refs do
    if let some n := (← get).refNames.get? d then
      match evalDescr env opts n with
      | .ok dv => cache := cache.insert d (← descrJson dv)
      | .error _ => pure ()
  let inl := inlineRefs t (cache.get? ·)
  if inl.compress == val.compress then return (t, none)
  return (t, some "expression tree with refs expanded differs from the evaluated value")

/-- `ParserInfo.collectTokens []`: the tokens a parser adds, **in Lean's order** (the order in
which `ParserAttribute.add` adds them to the token table; duplicates kept). v1 wrote them sorted
and deduplicated. -/
def tokensOf (info : ParserInfo) : Array String :=
  (info.collectTokens []).toArray

/-- Build the record of one registered parser. -/
def parserRecord (r : PReg) (opts : Options) (mainModule : Option Name := none) : WalkM Json := do
  let env ← getEnv
  let pst := parserExtension.getState env
  let ci ← getConstInfo r.decl
  let isDescr := isDescrTy ci.type
  modify fun s => { s with deps := {}, owner := toString r.decl }
  let (tree, form, err) ← if isDescr then
      let (t, e) ← descrTree r.decl opts
      pure (t, "descr", e)
    else
      let (b, _) ← walkBody r.decl
      pure (b, "expr", none)
  let tree := numberNatives (toString r.decl) tree
  let deps := (← get).deps
  -- the parser as Lean compiles it (lazily, like an imported entry)
  let (evalFt, toks, evalErr) := match mkParserOfConstantCore env opts pst.aliases pst.categories r.decl with
    | .ok (_, p) => (some p.info.firstTokens, tokensOf p.info, none)
    | .error e => (none, #[], some e)
  let ft := r.storedFt.orElse fun _ => evalFt
  let (kind, prec, lhsPrec) := match topNode tree with
    | some (k, p, l) => (k, toJson p, toJson l)
    | none => (Json.null, Json.null, Json.null)
  let mut fields : List (String × Json) := [
    ("type", jstr "parser"), ("cat", jname r.cat), ("decl", jname r.decl), ("kind", kind),
    ("leading", toJson r.leading), ("prio", toJson r.prio), ("prec", prec), ("lhs_prec", lhsPrec),
    ("first_tokens", match ft with | some f => ftJson f | none => Json.null),
    ("filed", match ft with | some f => jstr (ftFiled f) | none => Json.null)]
  if let (some f, some g) := (r.storedFt, evalFt) then
    unless ftEq f g do fields := fields ++ [("first_tokens_eval", ftJson g)]
  fields := fields ++ [("tokens", toJson toks),
    ("origin", jstr (if r.via == "builtin" then "builtin" else if isDescr then "descr" else "parser")),
    ("scope", jstr r.scope), ("ns", if r.ns.isAnonymous then Json.null else jname r.ns),
    ("reg_module", match r.regModule with | some m => jname m | none => Json.null),
    ("reg_index", match r.regIndex with | some i => toJson i | none => Json.null)]
  fields := fields ++ (← locFields r.decl mainModule) ++ r.extra
  fields := fields ++ [("tree_form", jstr form), ("tree", tree),
    ("refs", sortedNames deps)]
  if let some e := err then fields := fields ++ [("error", jstr e)]
  if let some e := evalErr then fields := fields ++ [("eval_error", jstr e)]
  return Json.mkObj fields

/-- Build the record of a named definition reached from some parser (or `none` to skip). -/
def defRecord (c : Name) (opts : Options) (mainModule : Option Name := none) : WalkM (Option Json) := do
  let env ← getEnv
  let some ci := env.find? c
    | return some (Json.mkObj [("type", jstr "def"), ("name", jname c), ("form", jstr "missing")])
  modify fun s => { s with deps := {}, owner := toString c }
  let loc ← locFields c mainModule
  if isDescrTy ci.type then
    let (t, e) ← descrTree c opts
    let deps := (← get).deps
    return some <| Json.mkObj ([("type", jstr "def"), ("name", jname c), ("form", jstr "descr"),
      ("trailing", toJson (ci.type.isConstOf ``Lean.TrailingParserDescr))] ++ loc ++
      [("tree", numberNatives (toString c) t), ("refs", sortedNames deps)] ++
      (match e with | some m => [("error", jstr m)] | none => []))
  unless ← resultIsParser ci.type do
    return some <| Json.mkObj ([("type", jstr "def"), ("name", jname c), ("form", jstr "not-a-parser"),
      ("type_pp", jstr (← ppE ci.type))] ++ loc)
  match ← classify c with
  | .prim => return none
  | .opaque reason =>
    return some <| Json.mkObj ([("type", jstr "def"), ("name", jname c), ("form", jstr "opaque"),
      ("reason", jstr reason), ("type_pp", jstr (← ppE ci.type))] ++ loc)
  | .comb =>
    let (body, ps) ← walkBody c
    let deps := (← get).deps
    return some <| Json.mkObj ([("type", jstr "def"), ("name", jname c), ("form", jstr "expr"),
      ("params", Json.arr ps)] ++ loc ++
      [("body", numberNatives (toString c) body), ("refs", sortedNames deps)])

/-- Last component of a `_regBuiltin` declaration (`…_regBuiltin.Lean.Parser.Term.app_1`): the
number after the last `_`, which counts the registrations made for one declaration. -/
def regSuffix (c : Name) : Nat :=
  match c with
  | .str _ s => ((s.splitOn "_").getLast?.bind String.toNat?).getD 0
  | _ => 0

/-- Source position of a declaration (line, column), for the order of builtin registrations. -/
def declPos (c : Name) : MetaM (Nat × Nat) := do
  match ← findDeclarationRanges? c with
  | some r => return (r.range.pos.line, r.range.pos.column)
  | none => return (0, 0)

/-- `_regBuiltin` declarations: `addBuiltin{Leading,Trailing}Parser cat decl (decl) prio`.

v2 `reg_index` of a builtin parser: its position among the builtin registrations of its
`reg_module`, in **source order**: by the position of the registered declaration in the module
(line, column), then by the counter that ends the name of the `_regBuiltin` declaration. Builtin
parsers are registered by the module initializers, which run the `[builtin_init]` declarations of
a module in the order they were compiled, and the parser attributes compile their registration
right after the declaration. (Checked against the real category tables by `grammardump order`.) -/
def builtinRegs (env : Environment) : MetaM (Array PReg) := do
  let mut out := #[]
  for (c, ci) in env.constants.toList do
    unless c.componentsRev.any (· == `_regBuiltin) do continue
    let some v := ci.value? (allowOpaque := true) | continue
    let leading := v.isAppOfArity ``Lean.Parser.addBuiltinLeadingParser 4
    let trailing := v.isAppOfArity ``Lean.Parser.addBuiltinTrailingParser 4
    unless leading || trailing do continue
    let args := v.getAppArgs
    let .const d _ := args[2]! | continue
    let cat : Name ← reduceEval args[0]!
    let prio : Nat := match args[3]! with
      | .lit (.natVal n) => n
      | _ => 0
    out := out.push { cat, decl := d, leading, prio, via := "builtin", regModule := moduleOf env c,
                      extra := [("reg_decl", jname c)] }
  -- reg_index: source order within the registering module
  let mut keyed : Array (PReg × Nat × Nat × Nat) := #[]
  for r in out do
    let (l, col) ← declPos r.decl
    let suffix := match r.extra.find? (·.1 == "reg_decl") with
      | some _ => regSuffix (r.extra.foldl (fun acc (k, v) => if k == "reg_decl" then
          (match v with | .str s => s.toName | _ => acc) else acc) .anonymous)
      | none => 0
    keyed := keyed.push (r, l, col, suffix)
  let byModule : Std.HashMap Name (Array (PReg × Nat × Nat × Nat)) :=
    keyed.foldl (init := {}) fun m x =>
      let k := x.1.regModule.getD .anonymous
      m.insert k ((m.getD k #[]).push x)
  let mut res := #[]
  for (_, xs) in byModule.toList do
    let sorted := xs.qsort fun (a, l1, c1, s1) (b, l2, c2, s2) =>
      l1 < l2 || (l1 == l2 && (c1 < c2 || (c1 == c2 && (s1 < s2 ||
        (s1 == s2 && toString a.cat < toString b.cat)))))
    for h : i in [0:sorted.size] do
      res := res.push { sorted[i].1 with regIndex := some i }
  return res.qsort (fun a b => toString a.decl < toString b.decl ||
    (toString a.decl == toString b.decl && toString a.cat < toString b.cat))

def unlistedLeanParser (st : St) : Array String := Id.run do
  let mut out := #[]
  for (c, k) in st.classes.toList do
    if let .opaque r := k then
      if (`Lean.Parser).isPrefixOf c then out := out.push s!"{c}: {r}"
  return out.qsort (· < ·)

/-- The four types of parser constants (`mkParserOfConstantAux` accepts exactly these). -/
def parserConstTypes : Array Name :=
  #[``Lean.Parser.Parser, ``Lean.Parser.TrailingParser, ``Lean.ParserDescr, ``Lean.TrailingParserDescr]

/-- What the dump of an environment computed inside `MetaM`. -/
structure EnvOut where
  lines : Array String
  catLines : Array String
  aliasLines : Array String
  modLines : Array String
  defNames : Array String
  stats : Json
  rootLines : Array String
  tokModLines : Array String
  constLines : Array String
  nsLines : Array String
  mapLines : Array String
  leaves : Array (String × String × String)
  fallbacks : Nat
  skippedLower : Array String
  scopedTokEntries : Nat
  nsCount : Nat
  /-- differences between the alias values found in the initializers and Lean's alias table -/
  aliasProblems : Array String

structure EnvCfg where
  imports : Array Name
  out : System.FilePath
  prims : System.FilePath
  /-- modules whose registrations are already dumped elsewhere (core) -/
  excludeModules : Option System.FilePath := none
  /-- def names already dumped elsewhere (core) -/
  excludeDefs : Option System.FilePath := none
  /-- v2: a lower environment's `<env>.jsonl`; the names of its `parser` and `def` records are not
  written again (with `excludeModules`: no record of an excluded module is written at all) -/
  excludeRecords : Option System.FilePath := none
  tag : String := "env"
  roots : Array (Name × String) := defaultRoots
  /-- the command line, for the report -/
  command : String := ""

/-- Names of the `parser` and `def` records of a dump file (strings or component arrays). -/
def readRecordNames (path : Option System.FilePath) : IO NameSet := do
  let some p := path | return {}
  let mut out : NameSet := {}
  for l in ← IO.FS.lines p do
    let .ok j := Json.parse l | continue
    let field := match j.getObjValAs? String "type" with
      | .ok "parser" => some "decl"
      | .ok "def" => some "name"
      | _ => none
    let some f := field | continue
    match j.getObjVal? f with
    | .ok (.str s) => out := out.insert (fromDisplay s)
    | .ok (.arr cs) =>
      let n := cs.foldl (init := Name.anonymous) fun n c => match c with
        | .str s => Name.mkStr n s
        | .num k => Name.mkNum n k.mantissa.toNat
        | _ => n
      out := out.insert n
    | _ => pure ()
  return out

def dumpEnv (cfg : EnvCfg) : IO UInt32 := do
  let t0 ← IO.monoNanosNow
  let prims ← readPrims cfg.prims
  let exclMods ← readNameSet cfg.excludeModules
  let lowerRecords ← readRecordNames cfg.excludeRecords
  let exclDefs : NameSet := (← readNameSet cfg.excludeDefs).foldl (init := lowerRecords)
    fun s n => s.insert n
  let mut opts : Options := {}
  opts := opts.set `maxHeartbeats (0 : Nat)
  unsafe enableInitializersExecution
  let env ← importModules (cfg.imports.map fun m => { module := m }) opts (loadExts := true)
    (level := .private)
  let t1 ← IO.monoNanosNow
  let pst := parserExtension.getState env
  let builtinCats ← builtinParserCategoriesRef.get
  let builtinToks ← builtinTokenTable.get
  let aliases ← parserAliasesRef.get
  let aliasInfo ← parserAliases2infoRef.get
  let aliasKind ← parserAlias2kindRef.get
  let modNames := env.header.moduleNames
  let modPos : Std.HashMap Name Nat := modNames.foldl (init := {}) fun m n => m.insert n m.size
  let excluded (m? : Option Name) : Bool := match m? with
    | some m => exclMods.contains m
    | none => false
  let res : EnvOut ← runMeta env opts do
    withoutExporting do
    let mut lines : Array String := #[]
    -- registrations
    let mut regs : Array PReg := #[]
    let mut allRegs : Std.HashMap Name NameSet := {}
    for r in ← builtinRegs env do
      allRegs := allRegs.insert r.cat ((allRegs.getD r.cat {}).insert r.decl)
      unless excluded (moduleOf env r.decl) do regs := regs.push r
    let mut catDecl : Std.HashMap Name (Name × String × Name × String × Nat) := {}
    let mut tokMods : Std.HashMap String Name := {}
    let mut scopedTokEntries : Nat := 0
    for h : i in [0:modNames.size] do
      let m := modNames[i]
      let entries := parserExtension.ext.getModuleEntries env i
      for h2 : j in [0:entries.size] do
        let e := entries[j]
        let (scope, ns, oe) := match e with
          | .global oe => ("global", Name.anonymous, oe)
          | .scoped ns oe => ("scoped", ns, oe)
        match oe with
        | .parser cat decl leading ft prio =>
          allRegs := allRegs.insert cat ((allRegs.getD cat {}).insert decl)
          unless exclMods.contains m do
            regs := regs.push { cat, decl, leading, prio, storedFt := some ft, via := "attribute",
                                scope, ns, regModule := some m, regIndex := some j }
        | .category cat decl beh =>
          catDecl := catDecl.insert cat (decl, behaviorStr beh, m, scope, j)
        | .token tk =>
          -- the module of a token: the first module with a GLOBAL token entry for it; scoped
          -- token entries are not listed (they are the `tokens` of the scoped parser records)
          if scope == "global" then
            unless tokMods.contains tk do tokMods := tokMods.insert tk m
          else scopedTokEntries := scopedTokEntries + 1
        | .kind _ => pure ()
    let topSet : NameSet := regs.foldl (init := {}) fun s r => s.insert r.decl
    let mut st : St := { prims }
    let mut nrec := 0
    for r in regs do
      let (j, st') ← ((parserRecord r opts).run {}).run st
      st := st'
      lines := lines.push j.compress
      nrec := nrec + 1
    -- unregistered ParserDescr constants (`syntax abbrev := ...`) and alias targets
    for (c, ci) in env.constants.toList do
      if isDescrTy ci.type && !topSet.contains c && !excluded (moduleOf env c) then
        unless st.enqueued.contains c do
          st := { st with enqueued := st.enqueued.insert c, queue := st.queue.push c }
    -- the constants the description compiler maps nodes to: a record for each, whether or not
    -- a built-in parser uses it (`nodeWithAntiquot` is used by none)
    let descrConsts ← descrCompilerConsts
    for c in descrConsts do
      unless excluded (moduleOf env c) || st.enqueued.contains c || topSet.contains c do
        st := { st with enqueued := st.enqueued.insert c, queue := st.queue.push c }
    -- aliases, with their values as Lean elaborated them (found in the initializers that
    -- register them, checked against the alias table)
    let (found, foundProblems) ← findAliasRegistrations
    let aliasProblems := foundProblems ++ (← checkAliasValues found aliases aliasInfo)
    let foundByAlias : Std.HashMap Name FoundAlias :=
      found.foldl (init := {}) fun m f => m.insert f.alias f
    let mut aliasLines : Array String := #[]
    for (n, v) in aliases do
      let info := aliasInfo.getD n {}
      let arity : Nat := match v with
        | .const _ => 0 | .unary _ => 1 | .binary _ => 2
      let decl := info.declName
      let declMod := moduleOf env decl
      unless excluded declMod do
        unless decl.isAnonymous || st.enqueued.contains decl || topSet.contains decl do
          if env.contains decl then
            st := { st with enqueued := st.enqueued.insert decl, queue := st.queue.push decl }
      -- the value: the payload of the registered `AliasValue`, walked like a parser body; the
      -- `native` leaves inside it are numbered with the alias name as owner
      let value ← match foundByAlias.get? n with
        | some f =>
          let owner := toString n
          let (j, st') ← ((do
              modify fun s => { s with deps := {}, owner := owner }
              walk f.payload : WalkM Json).run {}).run st
          st := st'
          pure (numberNatives owner j)
        | none => pure Json.null
      aliasLines := aliasLines.push (Json.mkObj [
        ("type", jstr "alias"), ("alias", jname n), ("arity", toJson arity), ("decl", jname decl),
        ("decl_module", match declMod with | some m => jname m | none => Json.null),
        ("stack_size", toJson info.stackSz?), ("auto_group_args", toJson info.autoGroupArgs),
        ("kind", match aliasKind.find? n with | some k => jname k | none => Json.null),
        ("new_here", toJson (!excluded declMod)), ("value", value)]).compress
    -- roots: parsers used directly by the frontend
    let mut rootLines : Array String := #[]
    for (rn, role) in cfg.roots do
      unless env.contains rn do continue
      if excluded (moduleOf env rn) then continue
      unless st.enqueued.contains rn || topSet.contains rn do
        st := { st with enqueued := st.enqueued.insert rn, queue := st.queue.push rn }
      let (ft, toks, err) := match evalParser env opts rn with
        | .ok p => (some p.info.firstTokens, tokensOf p.info, none)
        | .error e => (none, #[], some e)
      let loc ← locFields rn
      rootLines := rootLines.push (Json.mkObj ([("type", jstr "root"), ("name", jname rn), ("role", jstr role),
        ("first_tokens", match ft with | some f => ftJson f | none => Json.null),
        ("tokens", toJson toks)] ++ loc ++
        (match err with | some e => [("eval_error", jstr e)] | none => []))).compress
    -- definitions, in discovery order
    let mut i := 0
    let mut defNames : Array String := #[]
    let mut ndef := 0
    let mut skippedLower : Array String := #[]
    let mut unreached : Nat := 0
    -- phase 0: what the parsers, descriptions, aliases and roots reach (discovery order);
    -- phase 1 (W9): every other parser-typed constant of the environment's own modules, so that
    -- each constant `evalParserConst` or a quotation can name has a definition (e.g.
    -- `Lean.Parser.Term.matchAltExpr := matchAlt`, registered nowhere and reached by no parser).
    -- They are appended after phase 0 has drained, sorted by (module position, name), so the
    -- records of phase 0 keep their order and content; what they reach follows them.
    for phase in [0, 1] do
      if phase == 1 then
        let mut extra : Array (Nat × String × Name) := #[]
        for (c, ci) in env.constants.toList do
          if ci.isTheorem || ci.isCtor then continue
          unless isParserTy (← forallTelescope ci.type fun _ b => pure b) do continue
          let some m := moduleOf env c | continue
          if exclMods.contains m then continue
          if topSet.contains c || st.enqueued.contains c || exclDefs.contains c then continue
          extra := extra.push (modPos.getD m 0, toString c, c)
        extra := extra.qsort fun (a, n, _) (b, n', _) => a < b || (a == b && n < n')
        unreached := extra.size
        for (_, _, c) in extra do
          st := { st with enqueued := st.enqueued.insert c, queue := st.queue.push c }
      while i < st.queue.size do
        let c := st.queue[i]!
        i := i + 1
        if topSet.contains c || exclDefs.contains c then continue
        -- v2: no record of an excluded (lower-environment) module is written; a name the lower
        -- environment does not have is reported
        if excluded (moduleOf env c) then
          skippedLower := skippedLower.push (toString c)
          continue
        let (j?, st') ← ((defRecord c opts).run {}).run st
        st := st'
        if let some j := j? then
          lines := lines.push j.compress
          defNames := defNames.push (toString c)
          ndef := ndef + 1
    -- categories
    let mut catLines : Array String := #[]
    let mut uncovered : Array Json := #[]
    -- builtin categories: reg_index = position among the builtin categories of their module, in
    -- source order of the category declaration
    let mut builtinCatPos : Array (Name × Name × Nat × Nat) := #[]
    for (cn, cat) in builtinCats do
      let m := (moduleOf env cat.declName).getD .anonymous
      let (l, c) ← declPos cat.declName
      builtinCatPos := builtinCatPos.push (cn, m, l, c)
    let mut builtinCatIndex : Std.HashMap Name Nat := {}
    let mut perMod : Std.HashMap Name Nat := {}
    for (cn, m, _, _) in builtinCatPos.qsort (fun (_, m1, l1, c1) (_, m2, l2, c2) =>
        toString m1 < toString m2 || (m1 == m2 && (l1 < l2 || (l1 == l2 && c1 < c2)))) do
      let k := perMod.getD m 0
      builtinCatIndex := builtinCatIndex.insert cn k
      perMod := perMod.insert m (k + 1)
    for (cn, cat) in pst.categories do
      let declared := catDecl.get? cn
      let origin := if builtinCats.contains cn then "builtin" else "declared"
      let catMod : Option Name := match declared with
        | some (_, _, m, _, _) => some m
        | none => moduleOf env cat.declName
      let regIdx : Json := match declared with
        | some (_, _, _, _, j) => toJson j
        | none => match builtinCatIndex.get? cn with
          | some k => toJson k
          | none => Json.null
      let haveSet := allRegs.getD cn {}
      let mut miss := #[]
      for (k, _) in cat.kinds do
        unless haveSet.contains k do miss := miss.push (jname k)
      unless miss.isEmpty do
        uncovered := uncovered.push (Json.mkObj [("cat", jname cn), ("kinds", Json.arr miss)])
      let nLeadTok := cat.tables.leadingTable.foldl (fun n _ l => n + l.length) 0
      let nTrailTok := cat.tables.trailingTable.foldl (fun n _ l => n + l.length) 0
      catLines := catLines.push (Json.mkObj [
        ("type", jstr "category"), ("name", jname cn), ("decl", jname cat.declName),
        ("new_here", toJson (origin == "declared" && !excluded catMod)),
        ("behavior", jstr (behaviorStr cat.behavior)), ("origin", jstr origin),
        ("module", match catMod with | some m => jname m | none => Json.null),
        ("scope", jstr (match declared with | some (_, _, _, s, _) => s | none => "global")),
        ("reg_index", regIdx),
        ("kinds", toJson (cat.kinds.foldl (fun n _ _ => n + 1) 0)),
        ("leading_table_entries", toJson nLeadTok),
        ("leading_any", toJson cat.tables.leadingParsers.length),
        ("trailing_table_entries", toJson nTrailTok),
        ("trailing_any", toJson cat.tables.trailingParsers.length)]).compress
    -- categories that are only declared in scoped entries (not active here)
    for (cn, (d, beh, m, scope, j)) in catDecl.toList do
      if pst.categories.contains cn || exclMods.contains m then continue
      catLines := catLines.push (Json.mkObj [
        ("type", jstr "category"), ("name", jname cn), ("decl", jname d), ("behavior", jstr beh),
        ("origin", jstr "declared"), ("module", jname m), ("scope", jstr scope), ("active", toJson false),
        ("reg_index", toJson j), ("new_here", toJson true),
        ("kinds", toJson (0 : Nat)), ("leading_table_entries", toJson (0 : Nat)),
        ("leading_any", toJson (0 : Nat)), ("trailing_table_entries", toJson (0 : Nat)),
        ("trailing_any", toJson (0 : Nat))]).compress
    -- v2: parser-typed constants with their module
    let mut consts : Array (Nat × String × String) := #[]
    for (c, ci) in env.constants.toList do
      let .const ty _ := ci.type | continue
      unless parserConstTypes.contains ty do continue
      let some m := moduleOf env c | continue
      if exclMods.contains m then continue
      let line := (Json.mkObj [("type", jstr "const"), ("name", jname c), ("module", jname m),
        ("ty", jname ty)]).compress
      consts := consts.push (modPos.getD m 0, toString c, line)
    let constLines := (consts.qsort fun (a, n, _) (b, n', _) => a < b || (a == b && n < n')).map (·.2.2)
    -- v2: registered namespaces per module, in the order of the module's .olean entries
    let mut nsLines : Array String := #[]
    let mut nsCount := 0
    for h : mi in [0:modNames.size] do
      let m := modNames[mi]
      if exclMods.contains m then continue
      let names ← moduleNamespaces env mi
      if names.isEmpty then continue
      nsCount := nsCount + names.size
      nsLines := nsLines.push (Json.mkObj [("type", jstr "namespaces"), ("module", jname m),
        ("names", Json.arr (names.map jname))]).compress
    -- v2: mapping records
    let mut mapLines : Array String := #[]
    for n in st.mappings do
      match ← mappingPairs (mkConst n) with
      | some (special, normal) =>
        let pair (p : Char × Char) : Json := Json.arr #[jstr (String.singleton p.1), jstr (String.singleton p.2)]
        mapLines := mapLines.push (Json.mkObj [("type", jstr "mapping"), ("name", jname n),
          ("module", match moduleOf env n with | some m => jname m | none => Json.null),
          ("to_special", Json.arr (special.toArray.map pair)),
          ("to_normal", Json.arr (normal.toArray.map pair))]).compress
      | none =>
        st := { st with fallbacks := st.fallbacks + 1,
                        fallbackSamples := st.fallbackSamples.push s!"mapping {n} could not be evaluated" }
    let modLines := modNames.map toString
    let fb := Json.mkObj [("count", toJson st.fallbacks), ("samples", toJson st.fallbackSamples)]
    let stats := Json.mkObj [("parsers", toJson nrec), ("defs", toJson ndef),
      ("unreached_parser_consts", toJson unreached),
      ("uncovered_kinds", Json.arr uncovered), ("fallbacks", fb),
      ("unlisted_lean_parser_fn_users", toJson (unlistedLeanParser st)),
      ("descr_consts", Json.arr (descrConsts.map jname))]
    let tokModLines := tokMods.toArray.qsort (fun a b => a.1 < b.1) |>.map fun (tk, m) => s!"{tk}\t{m}"
    let leaves := st.leaves
    let fallbacks := st.fallbacks
    return ({ lines := lines, catLines := catLines, aliasLines := aliasLines, modLines := modLines, defNames := defNames, stats := stats, rootLines := rootLines, tokModLines := tokModLines, constLines := constLines, nsLines := nsLines, mapLines := mapLines, leaves := leaves, fallbacks := fallbacks, skippedLower := skippedLower, scopedTokEntries := scopedTokEntries, nsCount := nsCount, aliasProblems := aliasProblems } : EnvOut)
  let lines := res.lines
  let catLines := res.catLines
  let aliasLines := res.aliasLines
  let modLines := res.modLines
  let defNames := res.defNames
  let stats := res.stats
  let rootLines := res.rootLines
  let tokModLines := res.tokModLines
  let constLines := res.constLines
  let nsLines := res.nsLines
  let mapLines := res.mapLines
  let leaves := res.leaves
  let fallbacks := res.fallbacks
  let skippedLower := res.skippedLower
  let scopedTokEntries := res.scopedTokEntries
  let nsCount := res.nsCount
  let t2 ← IO.monoNanosNow
  let tokens := (getTokenTable env).values.qsort (· < ·)
  let hdr := Json.mkObj [
    ("type", jstr "header"), ("format", toJson (2 : Nat)), ("env", jstr cfg.tag),
    ("imports", Json.arr (cfg.imports.map jname)),
    ("lean_version", jstr Lean.versionString), ("modules", toJson modNames.size),
    ("token_count", toJson tokens.size), ("categories", toJson catLines.size),
    ("aliases", toJson aliasLines.size), ("roots", toJson rootLines.size), ("stats", stats),
    ("seconds", Json.mkObj [("import", toJson ((t1 - t0).toFloat / 1e9)),
      ("dump", toJson ((t2 - t1).toFloat / 1e9))])]
  let base := cfg.out.toString
  let base := if base.endsWith ".jsonl" then (base.dropEnd 6).toString else base
  -- token -> first module with a global token entry for it; `builtin` for the tokens of the
  -- builtin token table (registered by builtin parsers, whatever module repeats them)
  let tokMap : Std.HashMap String String := tokModLines.foldl (init := {}) fun m l =>
    match l.splitOn "\t" with
    | [tk, md] => m.insert tk md
    | _ => m
  let tokModule (tk : String) : String :=
    if (builtinToks.find? tk).isSome then "builtin" else tokMap.getD tk "builtin"
  writeLines cfg.out (#[hdr.compress] ++ catLines ++ rootLines ++ lines)
  writeLines (base ++ ".tokens.tsv") (#["token\tmodule"] ++ tokens.map fun tk => s!"{tk}\t{tokModule tk}")
  writeLines (base ++ ".tokens.txt") tokens
  writeLines (base ++ ".aliases.jsonl") aliasLines
  writeLines (base ++ ".modules.txt") modLines
  writeLines (base ++ ".defs.txt") defNames
  writeLines (base ++ ".consts.jsonl") constLines
  writeLines (base ++ ".namespaces.jsonl") nsLines
  writeLines (base ++ ".mappings.jsonl") mapLines
  -- report (stdout): leaves by class, skipped lower-environment names, scoped token entries
  let classes := #["literal", "param-dependent", "proof", "native", "mapping", "if"]
  for c in classes do
    let xs := leaves.filter (·.1 == c)
    IO.println s!"LEAVES\t{c}\t{xs.size}"
    for (_, owner, what) in xs do
      IO.println s!"LEAF\t{c}\t{owner}\t{what.replace "\n" " "}"
  IO.println s!"COUNTS\tparsers={(stats.getObjValAs? Nat "parsers").toOption.getD 0}\tdefs={defNames.size}\tcategories={catLines.size}\taliases={aliasLines.size}\troots={rootLines.size}\ttokens={tokens.size}\tmodules={modNames.size}\tconsts={constLines.size}\tnamespace_records={nsLines.size}\tnamespaces={nsCount}\tmappings={mapLines.size}\tscoped_token_entries={scopedTokEntries}"
  for n in skippedLower do IO.println s!"SKIPPED_LOWER_DEF\t{n}"
  for p in res.aliasProblems do IO.println s!"ALIAS_PROBLEM\t{p}"
  IO.println s!"{cfg.tag}: wrote {cfg.out} (fallbacks {fallbacks})"
  if fallbacks > 0 then
    IO.eprintln s!"{fallbacks} subterms are outside the v2 vocabulary (see stats.fallbacks in the header): the dump is not a valid v2 dump"
    return 3
  if !res.aliasProblems.isEmpty then
    IO.eprintln s!"{res.aliasProblems.size} alias values differ from Lean's alias table (ALIAS_PROBLEM lines): the dump is not a valid v2 dump"
    return 4
  return 0

/-- Candidate primitives: parser-typed constants of `Lean.Parser.*` modules that are written
against parser functions. -/
def listPrims (imports : Array Name) (out : System.FilePath) : IO Unit := do
  let opts : Options := ({} : Options).set `maxHeartbeats (0 : Nat)
  unsafe enableInitializersExecution
  let env ← importModules (imports.map fun m => { module := m }) opts (loadExts := true) (level := .private)
  let lines ← runMeta env opts do withoutExporting do
    let mut out := #[]
    for (c, ci) in env.constants.toList do
      let some m := moduleOf env c | continue
      unless (`Lean.Parser).isPrefixOf m do continue
      unless ← resultIsParser ci.type do continue
      let reason ← match ci.value? with
        | none => pure (some "no definition")
        | some v => try forallTelescope ci.type fun xs _ => touchesFn (mkAppN v xs)
                    catch ex => pure (some s!"error: {← ex.toMessageData.toString}")
      let kind := match reason with | some _ => "primitive" | none => "combinator"
      out := out.push s!"{c}\t{kind}\t{m}\t{arityOf ci.type}\t{(reason.getD "").replace "\n" " "}\t{← ppE ci.type}"
    return out.qsort (· < ·)
  writeLines out lines

end GD
