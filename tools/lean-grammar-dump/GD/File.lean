/-
GD.File: per-file mode. Processes one source file the way gold-tools/goldparse does (scoped mode:
elaborate only the commands that can change scope or syntax, with placeholders for declarations;
full mode: elaborate everything) and dumps every parser that the file's own commands add.

The helpers below (declarations, scope-command detection, placeholders, command runner) are
copied unchanged from the gold dump tool (`goldparse`, Main.lean), so that both tools process a
file the same way.
-/
import GD.Env
open Lean Elab Command Parser

namespace GD.FileMode

def identText (raw : Substring.Raw) (v : Name) : String :=
  let s := raw.toString
  if s.isEmpty then toString v else s

/-! ## Helpers -/

def srcText (input : String) (stx : Syntax) : String :=
  match stx.getPos?, stx.getTailPos? with
  | some b, some e => (Substring.Raw.mk input b e).toString
  | _, _ => ""

/-- Text of the first atom or identifier. -/
partial def firstTok : Syntax → Option String
  | .atom _ v => some v
  | .ident _ raw v _ => some (identText raw v)
  | .node _ _ args => args.findSome? firstTok
  | .missing => none

def hexHash (s : String) : String :=
  let h := hash s
  let hex := String.ofList (Nat.toDigits 16 h.toNat)
  "".pushn '0' (16 - hex.length) ++ hex


/-! ## Declarations -/

structure DeclInfo where
  keyword : String
  name : String
  modifiers : Array String
  attrs : Array Json
  range : Option (Nat × Nat)

def attrsOf (input : String) (attrsNode : Syntax) : Array Json := Id.run do
  -- attrsNode: (Lean.Parser.Term.attributes "@[" [attrInstance "," ...] "]")
  let mut out := #[]
  for inst in attrsNode[1].getArgs do
    if inst.getKind == ``Lean.Parser.Term.attrInstance then
      let kind := (firstTok inst[0]).getD ""
      let attr := inst[1]
      out := out.push <| Json.mkObj [
        ("name", toJson ((firstTok attr).getD "")),
        ("kind", toJson kind),
        ("attr_kind", toJson (toString attr.getKind)),
        ("text", toJson (srcText input inst))]
  out

/-- modifiers and attributes of a `declModifiers` node -/
def modsOf (input : String) (m : Syntax) : Array String × Array Json := Id.run do
  let mut mods := #[]
  let mut attrs := #[]
  if m.getKind == ``Lean.Parser.Command.declModifiers then
    if m[0].getNumArgs > 0 then mods := mods.push "docComment"
    if m[1].getNumArgs > 0 then attrs := attrsOf input m[1][0]
    for i in [2:m.getNumArgs] do
      let o := m[i]
      if o.getNumArgs > 0 then
        mods := mods.push ((firstTok o).getD (toString o[0].getKind))
  (mods, attrs)

def declIdText (input : String) (d : Syntax) : String :=
  -- declId = (Lean.Parser.Command.declId ident [".{" ...])
  if d.getKind == ``Lean.Parser.Command.declId then srcText input d[0]
  else if d.isIdent then srcText input d
  else ""

def rangeOf (stx : Syntax) : Option (Nat × Nat) :=
  match stx.getPos?, stx.getTailPos? with
  | some b, some e => some (b.byteIdx, e.byteIdx)
  | _, _ => none

partial def collectDecls (input : String) (stx : Syntax) : Array DeclInfo :=
  let k := stx.getKind
  if k == ``Lean.Parser.Command.declaration then
    let (mods, attrs) := modsOf input stx[0]
    let d := stx[1]
    let dk := d.getKind
    let mk (kw nm : String) (extra : Array String := #[]) : Array DeclInfo :=
      #[{ keyword := kw, name := nm, modifiers := mods ++ extra, attrs, range := rangeOf stx }]
    if dk == ``Lean.Parser.Command.abbrev then mk "abbrev" (declIdText input d[1])
    else if dk == ``Lean.Parser.Command.definition then mk "def" (declIdText input d[1])
    else if dk == ``Lean.Parser.Command.theorem then mk "theorem" (declIdText input d[1])
    else if dk == ``Lean.Parser.Command.opaque then mk "opaque" (declIdText input d[1])
    else if dk == ``Lean.Parser.Command.axiom then mk "axiom" (declIdText input d[1])
    else if dk == ``Lean.Parser.Command.example then mk "example" ""
    else if dk == ``Lean.Parser.Command.instance then
      let ak := (firstTok d[0]).toList.toArray
      let nm := if d[3].getNumArgs > 0 then declIdText input d[3][0] else ""
      mk "instance" nm ak
    else if dk == ``Lean.Parser.Command.inductive then mk "inductive" (declIdText input d[1])
    else if dk == ``Lean.Parser.Command.coinductive then mk "coinductive" (declIdText input d[1])
    else if dk == ``Lean.Parser.Command.classInductive then
      mk "class inductive" (declIdText input d[1])
    else if dk == ``Lean.Parser.Command.structure then
      let kw := if d[0].getKind == ``Lean.Parser.Command.classTk then "class" else "structure"
      mk kw (declIdText input d[1])
    else mk (toString dk) ""
  else if k == `lemma then
    -- Mathlib: declModifiers (group "lemma" declId declSig declVal)
    let (mods, attrs) := modsOf input stx[0]
    #[{ keyword := "lemma", name := declIdText input stx[1][1], modifiers := mods, attrs,
        range := rangeOf stx }]
  else if k == ``Lean.Parser.Command.classAbbrev then
    -- declModifiers "class " "abbrev " declId ...
    let (mods, attrs) := modsOf input stx[0]
    #[{ keyword := "class abbrev", name := declIdText input stx[3], modifiers := mods, attrs,
        range := rangeOf stx }]
  else if k == `Batteries.Tactic.Alias.alias then
    -- declModifiers "alias " ident " := " ident
    let (mods, attrs) := modsOf input stx[0]
    #[{ keyword := "alias", name := srcText input stx[2], modifiers := mods, attrs,
        range := rangeOf stx }]
  else if k == `Batteries.Tactic.Alias.aliasLR then
    -- declModifiers "alias " "⟨" binderIdent ", " binderIdent "⟩" " := " ident
    let (mods, attrs) := modsOf input stx[0]
    let nm := match stx[2].getPos?, stx[6].getTailPos? with
      | some b, some e => (Substring.Raw.mk input b e).toString
      | _, _ => ""
    #[{ keyword := "alias", name := nm, modifiers := mods, attrs, range := rangeOf stx }]
  else if k == ``Lean.Parser.Command.mutual then
    stx[1].getArgs.foldl (fun acc c => acc ++ collectDecls input c) #[]
  else if k == ``Lean.Parser.Command.in then
    collectDecls input stx[2]
  else #[]

def declJson (d : DeclInfo) : Json :=
  Json.mkObj [
    ("keyword", toJson d.keyword), ("name", toJson d.name),
    ("modifiers", toJson d.modifiers), ("attrs", Json.arr d.attrs),
    ("range", match d.range with | some (a, b) => toJson #[a, b] | none => Json.null)]

/-! ## Scope / syntax commands elaborated in `scoped` mode -/

def scopeKinds : Array Name := #[
  ``Lean.Parser.Command.namespace, ``Lean.Parser.Command.section, ``Lean.Parser.Command.end,
  ``Lean.Parser.Command.open, ``Lean.Parser.Command.set_option,
  ``Lean.Parser.Command.notation, ``Lean.Parser.Command.mixfix,
  ``Lean.Parser.Command.syntax, ``Lean.Parser.Command.syntaxAbbrev,
  ``Lean.Parser.Command.syntaxCat, ``Lean.Parser.Command.macro,
  ``Lean.Parser.Command.elab, ``Lean.Parser.Command.binderPredicate,
  ``Lean.Parser.Command.withWeakNamespace,
  ``Lean.Parser.Command.universe,
  `Mathlib.Notation3.notation3, `Mathlib.Tactic.scopedNS,
  -- Mathlib commands implemented by elaborators that define notation via `elabCommand`
  `Mathlib.Tactic.namePolyVarsOver, `Mathlib.Tactic.namePowerVarsOver]

/-- The parse-extending subset of `scopeKinds`. -/
def syntaxKinds : Array Name := #[
  ``Lean.Parser.Command.notation, ``Lean.Parser.Command.mixfix,
  ``Lean.Parser.Command.syntax, ``Lean.Parser.Command.syntaxAbbrev,
  ``Lean.Parser.Command.syntaxCat, ``Lean.Parser.Command.macro,
  ``Lean.Parser.Command.elab, ``Lean.Parser.Command.binderPredicate,
  `Mathlib.Notation3.notation3, `Mathlib.Tactic.scopedNS,
  -- Mathlib commands implemented by elaborators that define notation via `elabCommand`
  `Mathlib.Tactic.namePolyVarsOver, `Mathlib.Tactic.namePowerVarsOver]

def transientKinds : Array Name := #[
  ``Lean.Parser.Command.namespace, ``Lean.Parser.Command.section, ``Lean.Parser.Command.end,
  ``Lean.Parser.Command.open, ``Lean.Parser.Command.set_option, ``Lean.Parser.Command.universe]

/-- Should this command be elaborated in `scoped` mode? `in` is elaborated when its inner command is. -/
partial def isScopeCmd (stx : Syntax) : Bool :=
  let k := stx.getKind
  if scopeKinds.contains k then true
  else if k == ``Lean.Parser.Command.in then isScopeCmd stx[2]
  else false

/-- Does the command macro-expand (possibly in several steps, possibly into a sequence of commands)
into a scope/syntax command? Catches e.g. `register_simp_attr`, which expands into a `syntax`
for the new attribute. Elaborator-implemented commands are not seen through. -/
partial def expandsToScope (stx : Syntax) (depth : Nat) : CommandElabM Bool := do
  if depth == 0 then return false
  if stx.getKind == nullKind then
    for c in stx.getArgs do
      if ← expandsToScope c depth then return true
    return false
  -- only syntax-extending commands count here: macro expansions routinely wrap their payload in
  -- `namespace … end` / `section open … end` (e.g. core's expansion of `theorem A.b` into
  -- `namespace A theorem b end A`), which are transient
  let k := stx.getKind
  if syntaxKinds.contains k then return true
  if k == ``Lean.Parser.Command.in then return ← expandsToScope stx[2] depth
  if k == ``Lean.Parser.Command.withWeakNamespace then return ← expandsToScope stx[2] depth
  if transientKinds.contains k then return false
  let r ← try liftMacroM (expandMacroImpl? (← getEnv) stx) catch _ => pure none
  match r with
  | some (_, .ok stx') => expandsToScope stx' (depth - 1)
  | _ => return false

def checkExpandsToScope (ictx : Parser.InputContext) (cmdPos : String.Pos.Raw)
    (st : Command.State) (stx : Syntax) : IO Bool := do
  let ctx : Command.Context := {
    cmdPos, fileName := ictx.fileName, fileMap := ictx.fileMap, snap? := none, cancelTk? := none }
  match ← (EIO.toIO' <| ((expandsToScope stx 8) ctx).run { st with messages := .empty }) with
  | .ok (b, _) => pure b
  | .error _ => pure false

/-! ## Per-file processing -/

def moduleNameOf (rel : String) : Name :=
  let r := if rel.endsWith ".lean" then rel.dropEnd 5 |>.toString else rel
  (r.splitOn "/").foldl (fun n s => Name.mkStr n s) .anonymous

def msgJson (phase : String) (m : Message) : IO Json := do
  let txt ← m.data.toString
  return Json.mkObj [
    ("phase", toJson phase), ("severity", toJson (match m.severity with
      | .error => "error" | .warning => "warning" | .information => "info")),
    ("line", toJson m.pos.line), ("col", toJson (m.pos.column + 1)), ("msg", toJson txt)]
def runCmd (ictx : Parser.InputContext) (cmdPos : String.Pos.Raw) (st : Command.State)
    (stx : Syntax) : IO Command.State := do
  let ctx : Command.Context := {
    cmdPos, fileName := ictx.fileName, fileMap := ictx.fileMap, snap? := none, cancelTk? := none }
  let st0 := { st with messages := .empty, traceState := {}, snapshotTasks := #[] }
  let (_out, res) ← IO.FS.withIsolatedStreams (isolateStderr := true) do
    EIO.toIO' <| ((elabCommandTopLevel stx) ctx).run st0
  match res with
  | .ok ((), st') => pure st'
  | .error e => do
      let msg : Message := {
        fileName := ictx.fileName, pos := ictx.fileMap.toPosition cmdPos, severity := .error,
        data := m!"[goldparse] uncaught elaboration exception: {e.toMessageData}" }
      pure { st0 with messages := st0.messages.add msg }

def scopeOpens (sc : Scope) : Array String :=
  sc.openDecls.reverse.toArray.map toString

/-- options that differ between two option sets (keys only) -/
def optsKey (o : Options) : String := toString o

/-- Names (as written) a declaration introduces, for `scoped`-mode placeholders. -/
def placeholderNames (d : DeclInfo) : Array String :=
  if d.name.isEmpty then #[]
  else if d.name.startsWith "⟨" then
    -- `alias ⟨a, b⟩ := foo`
    let inner := ((d.name.drop 1).dropEnd 1).toString
    (inner.splitOn ",").toArray.map (fun x => x.trimAscii.toString) |>.filter (fun x => !x.isEmpty && x != "_")
  else #[d.name]

/-- The placeholder type: a value of it can be applied to any number of arguments of any type. -/
def placeholderPrelude : Array String := #[
  "structure _root_.«_goldparse».PH : Type",
  "instance _root_.«_goldparse».instCoeFunPH.{u} : CoeFun _root_.«_goldparse».PH " ++
    "(fun _ => {α : Sort u} → α → _root_.«_goldparse».PH) := ⟨fun _ _ _ => ⟨⟩⟩"]

def runSrcCmds (ictx : Parser.InputContext) (cmdPos : String.Pos.Raw) (st : Command.State)
    (srcs : Array String) : IO (Command.State × Array String) := do
  let mut st := st
  let mut errs := #[]
  for src in srcs do
    match Parser.runParserCategory st.env `command src with
    | .ok cstx =>
      let msgs := st.messages
      st ← runCmd ictx cmdPos { st with messages := .empty } cstx
      for m in st.messages.toList do
        if m.severity == .error then errs := errs.push (← m.data.toString)
      st := { st with messages := msgs }
    | .error e => errs := errs.push e
  return (st, errs)

/--
`scoped` mode does not elaborate declarations. So that later scope/syntax commands can still
resolve the names of this file's declarations (`open Foo (bar)`, `notation … => bar`, `open Foo`
for a namespace created only by declarations), each declaration is replaced by a placeholder
`axiom NAME.{u} : {α : Sort u} → α` in the current scope, plus `namespace NAME end NAME` for
types (so `NAME` exists as a namespace). Messages of these placeholders are discarded. They never
touch the parser state.
-/
def addPlaceholders (ictx : Parser.InputContext) (cmdPos : String.Pos.Raw) (st : Command.State)
    (decls : Array DeclInfo) : IO Command.State := do
  let mut st := st
  for d in decls do
    let vis := if d.modifiers.contains "private" then "private "
      else if d.modifiers.contains "protected" then "protected " else ""
    for nm in placeholderNames d do
      let mut srcs := #[s!"{vis}axiom {nm} : _root_.«_goldparse».PH"]
      if ["structure", "class", "inductive", "class inductive", "coinductive"].contains d.keyword then
        srcs := srcs.push s!"namespace {nm}" |>.push s!"end {nm}"
      let (st', _) ← runSrcCmds ictx cmdPos st srcs
      st := st'
  return st

-- (end of copied part)

/-! ## Parser additions of one command -/

structure EntryInfo where
  scope : String
  ns : Name
  leading : Bool
  ft : FirstTokens
  prio : Nat
  regIndex : Nat

/-- the entries `addEntry` recorded for export since `ne0` -/
def newExportEntries (env0 env1 : Environment) :
    List (ScopedEnvExtension.Entry ParserExtension.OLeanEntry) :=
  let ne0 := (parserExtension.ext.getState env0).newEntries
  let ne1 := (parserExtension.ext.getState env1).newEntries
  ne1.take (ne1.length - ne0.length)

/-- priorities of the table entries added to a category between two states -/
def newPrios (c0? : Option ParserCategory) (c1 : ParserCategory) : Array Nat := Id.run do
  let mut out := #[]
  let t1 := c1.tables
  let len0Lead (tk : Name) : Nat := match c0? with
    | some c0 => (c0.tables.leadingTable.get? tk).map (·.length) |>.getD 0
    | none => 0
  let len0Trail (tk : Name) : Nat := match c0? with
    | some c0 => (c0.tables.trailingTable.get? tk).map (·.length) |>.getD 0
    | none => 0
  for (tk, l) in t1.leadingTable do
    for (_, p) in l.take (l.length - len0Lead tk) do out := out.push p
  for (tk, l) in t1.trailingTable do
    for (_, p) in l.take (l.length - len0Trail tk) do out := out.push p
  let n0 := match c0? with | some c0 => c0.tables.leadingParsers.length | none => 0
  for (_, p) in c1.tables.leadingParsers.take (c1.tables.leadingParsers.length - n0) do out := out.push p
  let m0 := match c0? with | some c0 => c0.tables.trailingParsers.length | none => 0
  for (_, p) in c1.tables.trailingParsers.take (c1.tables.trailingParsers.length - m0) do out := out.push p
  return out

/-- Records for the parsers / categories a command added (env0 → env1). -/
def additions (env0 env1 : Environment) (opts : Options) (mainModule : Name) (line : Nat)
    (cmdKind : Name) (st : St) (recorded : NameSet) : IO (Array Json × Array Json × St × Array Name) := do
  let s0 := parserExtension.getState env0
  let s1 := parserExtension.getState env1
  let mut entries : Std.HashMap Name (Name × EntryInfo) := {}
  let mut order : Array Name := #[]
  -- v2 reg_index: position among all entries the file exports (newEntries, oldest first)
  let base := (parserExtension.ext.getState env0).newEntries.length
  let mut pos := base
  let mut catEntries : Std.HashMap Name (String × Nat) := {}
  for e in (newExportEntries env0 env1).reverse do
    match e with
    | .global (.parser cat decl leading ft prio) =>
      entries := entries.insert decl (cat, { scope := "global", ns := .anonymous, leading, ft, prio, regIndex := pos })
      order := order.push decl
    | .scoped ns (.parser cat decl leading ft prio) =>
      entries := entries.insert decl (cat, { scope := "scoped", ns, leading, ft, prio, regIndex := pos })
      order := order.push decl
    | .global (.category cat _ _) => catEntries := catEntries.insert cat ("global", pos)
    | .scoped _ (.category cat _ _) => catEntries := catEntries.insert cat ("scoped", pos)
    | _ => pure ()
    pos := pos + 1
  let mut regs : Array PReg := #[]
  let mut seen : NameSet := {}
  let mut cats : Array Json := #[]
  let extra := [("cmd_line", toJson line), ("cmd_kind", jname cmdKind)]
  for (cn, c1) in s1.categories do
    let c0? := s0.categories.find? cn
    if c0?.isNone then
      -- the fields of a `category` record (format 2); the counts are those right after the
      -- declaring command, `reg_index` as for the file's parser entries
      let (scope, ri) : String × Json := match catEntries.get? cn with
        | some (sc, i) => (sc, toJson i)
        | none => ("global", Json.null)
      let nLeadTok := c1.tables.leadingTable.foldl (fun n _ l => n + l.length) 0
      let nTrailTok := c1.tables.trailingTable.foldl (fun n _ l => n + l.length) 0
      cats := cats.push (Json.mkObj [("type", jstr "category"), ("name", jname cn),
        ("decl", jname c1.declName), ("behavior", jstr (behaviorStr c1.behavior)),
        ("origin", jstr "declared"), ("module", jname mainModule), ("scope", jstr scope),
        ("new_here", toJson true), ("reg_index", ri),
        ("kinds", toJson (c1.kinds.foldl (fun n _ _ => n + 1) 0)),
        ("leading_table_entries", toJson nLeadTok),
        ("leading_any", toJson c1.tables.leadingParsers.length),
        ("trailing_table_entries", toJson nTrailTok),
        ("trailing_any", toJson c1.tables.trailingParsers.length)])
    let mut fresh := #[]
    for (k, _) in c1.kinds do
      unless c0?.any (·.kinds.contains k) do fresh := fresh.push k
    if fresh.isEmpty then continue
    let prios := newPrios c0? c1
    let prioGuess : Option Nat := match prios.toList.eraseDups with
      | [p] => some p
      | _ => none
    for k in fresh do
      seen := seen.insert k
      -- a kind that becomes visible because `open`/`namespace` activated a scoped entry of an
      -- imported module, or re-activated one of this file, is not an addition
      if !entries.contains k && ((env1.getModuleIdxFor? k).isSome || recorded.contains k) then
        continue
      match entries.get? k with
      | some (cat, ei) =>
        regs := regs.push {
          cat, decl := k, leading := ei.leading, prio := ei.prio, storedFt := some ei.ft,
          via := "attribute", scope := ei.scope, ns := ei.ns, regModule := some mainModule,
          regIndex := some ei.regIndex, extra := extra ++ [("attr_kind", jstr ei.scope)] }
      | none =>
        let leading := match mkParserOfConstantCore env1 opts s1.aliases s1.categories k with
          | .ok (l, _) => l
          | .error _ => true
        let pf : List (String × Json) := if prioGuess.isNone then [("prio_candidates", toJson prios)] else []
        regs := regs.push {
          cat := cn, decl := k, leading, prio := prioGuess.getD 0, via := "attribute",
          scope := "local", regModule := some mainModule, extra := extra ++ [("attr_kind", jstr "local")] ++ pf }
  -- scoped entries of namespaces that are not open at this point
  for k in order do
    if seen.contains k then continue
    if let some (cat, ei) := entries.get? k then
      regs := regs.push {
        cat, decl := k, leading := ei.leading, prio := ei.prio, storedFt := some ei.ft,
        via := "attribute", scope := ei.scope, ns := ei.ns, regModule := some mainModule,
        regIndex := some ei.regIndex, extra := extra ++ [("attr_kind", jstr ei.scope), ("active", toJson false)] }
  let (recs, st) ← runMeta env1 opts do withoutExporting do
    let mut st := st
    let mut out := #[]
    for r in regs do
      let (j, st') ← ((parserRecord r opts (mainModule := some mainModule)).run {}).run st
      st := st'
      out := out.push j
    return (out, st)
  return (recs, cats, st, regs.map (·.decl))

structure FCfg where
  src : System.FilePath := "."
  out : System.FilePath := "."
  mode : String := "auto"
  force : Bool := false
  /-- set Mathlib's lakefile `leanOptions` (off for the files of other packages and for tests) -/
  mathlibOpts : Bool := true
  /-- extra options `-D name=value`, set before the header is processed -/
  extraOpts : Array (Name × DataValue) := #[]
  /-- the main module name (default: from the relative path) -/
  moduleName : Option Name := none
  /-- lower environments' `<env>.jsonl` (unused by the per-file records; kept for the command line) -/
  excludeRecords : Array String := #[]

structure FResult where
  lines : Array String
  needRerun : Array String
  stats : Json

def processFile (cfg : FCfg) (prims : NameSet) (rel : String) (mode : String) : IO FResult := do
  let t0 ← IO.monoNanosNow
  let input ← IO.FS.readFile (cfg.src / rel)
  let ictx := Parser.mkInputContext input rel
  let (header, mps, hmsgs) ← Parser.parseHeader ictx
  let mut opts : Options := {}
  if cfg.mathlibOpts then
    -- Mathlib's `leanOptions` from its lakefile (the linter options are omitted), as goldparse
    opts := opts.setBool `pp.unicode.fun true
    opts := opts.setBool `autoImplicit false
    opts := opts.set `maxSynthPendingDepth (3 : Nat)
  for (n, v) in cfg.extraOpts do
    opts := opts.insert n v
  opts := opts.setBool `Elab.async false
  if mode == "scoped" then opts := opts.setBool `quotPrecheck false
  let mainModule := cfg.moduleName.getD (moduleNameOf rel)
  unsafe enableInitializersExecution
  let (env, hmsgs2) ← Elab.processHeader header opts hmsgs ictx (leakEnv := false)
    (mainModule := mainModule)
  let importFailed := hmsgs2.hasErrors
  let envAfterHeader := env
  let mut reasons : Array String := #[]
  if importFailed then reasons := reasons.push "import-failure"
  let mut st := Command.mkState env {} opts
  if mode == "scoped" && !importFailed then
    let (st', errs) ← runSrcCmds ictx 0 st placeholderPrelude
    unless errs.isEmpty do throw <| IO.userError s!"placeholder prelude failed: {errs}"
    st := st'
  let mut mps := mps
  let mut out : Array String := #[]
  let mut walkSt : St := { prims }
  let mut recorded : NameSet := {}
  let mut nCmd := 0
  let mut nParsers := 0
  let mut errSamples : Array Json := #[]
  unless importFailed do
    repeat
      let scope := st.scopes.head!
      let pmctx : Parser.ParserModuleContext := {
        env := st.env, options := scope.opts,
        currNamespace := scope.currNamespace, openDecls := scope.openDecls }
      let cmdPos := mps.pos
      let (stx, mps', pmsgs) := Parser.parseCommand ictx pmctx mps .empty
      mps := mps'
      if stx.isOfKind ``Lean.Parser.Command.eoi then break
      let terminal := Parser.isTerminalCommand stx
      nCmd := nCmd + 1
      let decls := collectDecls input stx
      let declaresParser := decls.any fun d => d.attrs.any fun a =>
        match a.getObjValAs? String "name" with
        | .ok n => n.endsWith "_parser"
        | .error _ => false
      let doElab ← if mode == "full" then pure true
        else if isScopeCmd stx || declaresParser then pure true
        else checkExpandsToScope ictx cmdPos st stx
      let line := (ictx.fileMap.toPosition (stx.getPos?.getD cmdPos)).line
      let parseErr := pmsgs.hasErrors || stx.hasMissing
      if parseErr && mode == "scoped" && !reasons.contains "parse-error" then
        reasons := reasons.push "parse-error"
      if parseErr && errSamples.size < 20 then
        -- the reader requires `msg` (`DumpRunError`): the first parse error, or the missing node
        let pmsg ← match pmsgs.toList.find? (·.severity == .error) with
          | some m => pure (trunc (← m.data.toString) 200)
          | none => pure "syntax tree with missing nodes"
        errSamples := errSamples.push (Json.mkObj [("line", toJson line), ("phase", jstr "parse"),
          ("msg", jstr pmsg)])
      if doElab then
        let envBefore := st.env
        st ← runCmd ictx cmdPos st stx
        let mut elabErr := false
        for m in st.messages.toList do
          if m.severity == .error then
            elabErr := true
            if errSamples.size < 20 then
              errSamples := errSamples.push (Json.mkObj [("line", toJson m.pos.line), ("phase", jstr "elab"),
                ("msg", jstr (trunc (← m.data.toString) 200))])
        if elabErr && mode == "scoped" && !reasons.contains "scope-command-elab-error" then
          reasons := reasons.push "scope-command-elab-error"
        st := { st with messages := .empty }
        if (unsafe ptrAddrUnsafe (parserExtension.getState st.env)) !=
            (unsafe ptrAddrUnsafe (parserExtension.getState envBefore)) ||
            (newExportEntries envBefore st.env).length > 0 then
          let (recs, cats, ws, ds) ← additions envBefore st.env scope.opts mainModule line stx.getKind walkSt recorded
          walkSt := ws
          for d in ds do recorded := recorded.insert d
          for c in cats do out := out.push c.compress
          for r in recs do out := out.push r.compress
          nParsers := nParsers + recs.size
      if mode == "scoped" && !doElab && !decls.isEmpty then
        st ← addPlaceholders ictx cmdPos st decls
        st := { st with messages := .empty }
      if terminal then break
  -- definitions reached from the file's parsers
  let mut defLines := #[]
  -- the layers below (`--exclude-records`): their `def` and `parser` records are not repeated
  let mut lower : NameSet := {}
  for p in cfg.excludeRecords do
    lower := (← readRecordNames (some p)).foldl (init := lower) fun s n => s.insert n
  let (dl, wsFinal) ← runMeta st.env opts do withoutExporting do
    let mut ws := walkSt
    let mut i := 0
    let mut acc := #[]
    -- phase 0: what the file's parsers reach; phase 1 (W9, full mode only, as the `const`
    -- records below): every other parser-typed constant the file declares (an unregistered
    -- `syntax … := …` abbreviation, a `def p : Parser := …`), sorted by name, appended after
    -- phase 0 so that its records keep their order
    for phase in [0, 1] do
      if phase == 1 && mode == "full" then
        let mut extra : Array Name := #[]
        for (c, ci) in st.env.constants.map₂.toList do
          if ci.isTheorem || ci.isCtor then continue
          let b ← Meta.forallTelescope ci.type fun _ b => pure b
          unless isParserTy b || isDescrTy b.cleanupAnnotations do continue
          if recorded.contains c || ws.enqueued.contains c || lower.contains c then continue
          extra := extra.push c
        extra := extra.qsort (fun a b => toString a < toString b)
        for c in extra do
          ws := { ws with enqueued := ws.enqueued.insert c, queue := ws.queue.push c }
      while i < ws.queue.size do
        let c := ws.queue[i]!
        i := i + 1
        if lower.contains c then continue
        let (j?, ws') ← ((defRecord c opts (mainModule := some mainModule)).run {}).run ws
        ws := ws'
        if let some j := j? then acc := acc.push j.compress
    return (acc, ws)
  defLines := dl
  -- v2: the parser-typed constants the file declares, and the namespaces it registers
  -- (full mode only, like the namespaces below: in scoped mode a parser-typed `def` without a
  -- parser attribute becomes a placeholder axiom, so the list would be incomplete)
  let mut constRows : Array (String × String) := #[]
  for (c, ci) in (if mode == "full" then st.env.constants.map₂.toList else []) do
    let .const ty _ := ci.type | continue
    unless parserConstTypes.contains ty do continue
    constRows := constRows.push (toString c, (Json.mkObj [("type", jstr "const"), ("name", jname c),
      ("module", jname mainModule), ("ty", jname ty)]).compress)
  let constLines := (constRows.qsort (fun a b => a.1 < b.1)).map (·.2)
  -- the namespaces registered while the file was processed: those of the final environment that
  -- the environment after the header does not have. Only in full mode: scoped mode replaces the
  -- declarations by placeholders (`_goldparse` prelude, `axiom` + `namespace NAME end NAME`), so
  -- its namespaces are those of the placeholders, not Lean's; a scoped-mode dump has no
  -- `namespaces` record.
  let importedNs : NameSet := (envAfterHeader.getNamespaces).fold (init := {}) fun s n => s.insert n
  let localNs := if mode != "full" then #[] else
    (st.env.getNamespaces).fold (init := #[]) fun acc n =>
      if importedNs.contains n then acc else acc.push n
  let localNs := localNs.qsort Name.quickLt
  let nsLines : Array String := if localNs.isEmpty then #[] else
    #[(Json.mkObj [("type", jstr "namespaces"), ("module", jname mainModule),
      ("names", Json.arr (localNs.map jname))]).compress]
  defLines := defLines ++ constLines ++ nsLines
  let t1 ← IO.monoNanosNow
  for f in wsFinal.fallbackSamples do IO.println s!"FALLBACK\t{rel}\t{f.replace "\n" " "}"
  let fbFields : List (String × Json) := if wsFinal.fallbacks == 0 then [] else
    [("fallbacks", Json.mkObj [("count", toJson wsFinal.fallbacks), ("samples", toJson wsFinal.fallbackSamples)])]
  let stats := Json.mkObj (fbFields ++ [("commands", toJson nCmd), ("parsers", toJson nParsers),
    ("defs", toJson dl.size), ("errors", Json.arr errSamples),
    ("seconds", toJson ((t1 - t0).toFloat / 1e9))])
  let hdr := Json.mkObj [("type", jstr "header"), ("format", toJson (2 : Nat)), ("file", jstr rel), ("module", jname mainModule),
    ("mode", jstr mode), ("import_failed", toJson importFailed), ("stats", stats),
    ("lean_version", jstr Lean.versionString)]
  return { lines := #[hdr.compress] ++ out ++ defLines, needRerun := reasons, stats }

def setField (k : String) (v : Json) (j : Json) : Json :=
  match j with
  | .obj kvs => .obj (kvs.insert k v)
  | other => other

def patchHeader (lines : Array String) (f : Json → Json) : Array String :=
  match Json.parse lines[0]! with
  | .ok j => lines.set! 0 (f j).compress
  | .error _ => lines

end GD.FileMode

namespace GD
open GD.FileMode

def handleFile (cfg : FCfg) (prims : NameSet) (rel : String) : IO Unit := do
  let base := if rel.endsWith ".lean" then (rel.dropEnd 5).toString else rel
  let outPath := cfg.out / (base ++ ".jsonl")
  if !cfg.force && (← outPath.pathExists) then
    IO.println s!"SKIP\t{rel}"
    return
  let t0 ← IO.monoNanosNow
  let fin (m : String) : IO Unit := do
    IO.println s!"DONE\t{rel}\t{m}\t{(((← IO.monoNanosNow) - t0).toFloat / 1e9)}"
  if cfg.mode == "auto" then
    let r ← processFile cfg prims rel "scoped"
    if r.needRerun.isEmpty then
      writeLines outPath (patchHeader r.lines (setField "rerun_reasons" (toJson ([] : List String))))
      fin "scoped"
      return
    let r2 ← processFile cfg prims rel "full"
    writeLines outPath (patchHeader r2.lines (fun j => j |> setField "rerun_reasons" (toJson r.needRerun)
      |> setField "scoped_attempt_stats" r.stats))
    fin "full"
  else
    let r ← processFile cfg prims rel cfg.mode
    writeLines outPath (patchHeader r.lines (setField "rerun_reasons" (toJson ([] : List String))))
    fin cfg.mode

end GD
