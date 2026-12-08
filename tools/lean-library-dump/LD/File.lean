/-
LD.File: one toolchain-only file through Lean's frontend, in process (plan `PLAN-elab-core.md`, D7
`--file`, D12; wave E0 parts 1c and 1f).

  librarydump file --src FILE --out DIR --async true|false [--macro-calls true|false]
                   [--main-module NAME] [-D name=value]…

The file is elaborated exactly as the infoview oracle's recorder does it
(`tools/infoview-oracle/Recorder.lean`, `run`): `Parser.parseHeader`, `processHeader` with
`leakEnv := true` and `mainModule :=` the file's stem (or `--main-module`), options `{}` with
`Elab.async` as `--async` says (plus `-D` options), then Lean's own command loop
`Language.Lean.processCommands` (`Lean/Language/Lean.lean:797`, what `IO.processCommands` runs).
`--async false` is the mode of the infoview oracle's `steps.jsonl` (gate G-Y); `--async true` is
the mode of `lean -o` and of the toolchain's `.olean` files (gate G-S). The two name some
auxiliary declarations differently (RECORDS.md section 6). The mode is written into the summary
record (`elabAsync`).
After the loop, every command snapshot is read: the command state after it
(`CommandElaboratingSnapshot.resultSnap`), its info tree (`infoTreeSnap`) and its diagnostics
(the snapshot tree below it). Per command it writes:

* the constants the command added (`getLocalConstantInfos`, `Lean/Environment.lean:1367`, the
  ones not present after the previous command), aux constants included, each exported with an
  pool keyed by the written record (`LD.Basic.exprIdx`: `Expr.equal` sharing, D12) into `DIR/<stem>.export.ndjson`;
  constants of the imported library are referred to by name only (the reader resolves them
  against the library dump); unsafe and `partial` constants are listed and not exported
  (the rule of D7, `LD.Basic.exclusion`: not `safe`);
* the table entries it added: every table of the library dump (`LD.Tables`, the registered simp
  and simproc sets) over the current module's entries (`mkModuleData env .private`, the entries
  `lean -o` writes for a non-module file), as the difference to the previous command;
* its messages (parse and elaboration, linters included) with severity, positions and text;
* the main module name, the quotation context (`withInitQuotContext`, `Lean/Elab/Command.lean:894`:
  the hint is `hash` of the trimmed command text; the contexts the command added to
  `usedQuotCtxts`), the macro-scope counter `nextMacroScope` before and after, and the macro
  scopes and contexts of the hygienic names in the added constants;
* its macro expansions (every `MacroExpansionInfo` of its info tree, with the macro declaration
  that `expandMacroImpl?`, `Lean/Elab/Util.lean:160`, selects for the input syntax);
* with `--async false` (and `--macro-calls` not `false`): every call of a macro while the command
  was elaborated, failed and backtracked alternatives included (`LD.MacroCalls`), each with its
  outcome and whether the command's info tree shows it;
* `ppSignature` and `ppExpr` of the type of every added constant.

Files: `DIR/<stem>.export.ndjson` (lean4export 3.1.0 records), `DIR/<stem>.commands.jsonl` (one
record per command, then a `summary` record). The record shapes are in `RECORDS.md`, section 6.
-/
import LD.Run
import LD.MacroCalls
open Lean Elab

namespace LD.File

/-! ## Export of the file's own constants

`LD.Basic.dumpConstantE` (a port of `LeanExport.dumpConstant`) with `skipImported` set: a constant
of an imported module is referred to by name and not written. -/

/-! ## Running the exporter and the tables on one command's environment -/

structure Pools where
  le : LeanExport.State
  tab : TabState

/-- Run `act` on `env` with the pools carried over from the previous command. -/
def onEnv (env : Environment) (pools : IO.Ref Pools) (act : M α) : IO α := do
  let p ← pools.get
  let ((a, tab), le) ← StateT.run (ReaderT.run (StateT.run act p.tab) (LeanExport.Context.mk env)) p.le
  pools.set { le, tab }
  return a

/-- Every table record of the current module (all tables of `LD.Tables` and the registered simp
and simproc sets), as lines without their `pos` field (`pos` is the position in the module's
export array, which a later entry can shift), grouped by table. -/
def tableLines (env : Environment) (tables : Array Table) (modJ : Json) (pools : IO.Ref Pools)
    : IO (Array (String × String)) := do
  let md ← mkModuleData env .private
  let mut cur : Std.HashMap Name (Array EnvExtensionEntry) := {}
  for (n, es) in md.entries do cur := cur.insert n es
  currentEntriesRef.set (some cur)
  let res ← onEnv env pools do
    modify fun s => { s with tables := {}, order := #[] }
    for t in tables do
      t.dump env 0 modJ
    let st ← get
    let mut out : Array (String × String) := #[]
    for t in st.order do
      for l in st.tables.getD t #[] do
        match Json.parse l with
        | .ok (.obj kvs) => out := out.push (t, (Json.obj (kvs.erase "pos")).compress)
        | _ => out := out.push (t, l)
    return out
  currentEntriesRef.set none
  return res

/-- The elements of `after` that are not in `before`, as multisets, in the order of `after`. -/
def multisetDiff (before after : Array (String × String)) : Array (String × String) := Id.run do
  let mut cnt : Std.HashMap (String × String) Nat := {}
  for x in before do cnt := cnt.insert x (cnt.getD x 0 + 1)
  let mut out := #[]
  for x in after do
    match cnt.get? x with
    | some (k + 1) => cnt := cnt.insert x k
    | _ => out := out.push x
  return out

/-! ## Observations on a command -/

def sevStr : MessageSeverity → String
  | .error => "error" | .warning => "warning" | .information => "information"

def posJson (fm : FileMap) (p : Position) : Json :=
  Json.mkObj [("line", toJson p.line), ("column", toJson p.column), ("byte", toJson (fm.ofPosition p).byteIdx)]

def msgJson (fm : FileMap) (phase : String) (m : Message) : IO Json := do
  return Json.mkObj [("phase", Json.str phase), ("severity", Json.str (sevStr m.severity)),
    ("pos", posJson fm m.pos), ("endPos", match m.endPos with | some e => posJson fm e | none => Json.null),
    ("keepFullRange", toJson m.keepFullRange), ("text", Json.str (← m.data.toString))]

/-- Names that occur in a constant: its name, its level parameters, every binder name of its
type and value (each shared subterm visited once). -/
partial def namesOfExpr (e : Expr) (acc : Array Name) (seen : Std.HashSet USize) : Array Name × Std.HashSet USize :=
  let p := unsafe ptrAddrUnsafe e
  if seen.contains p then (acc, seen) else
  let seen := seen.insert p
  match e with
  | .lam n d b _ | .forallE n d b _ =>
    let (acc, seen) := namesOfExpr d (acc.push n) seen
    namesOfExpr b acc seen
  | .letE n d v b _ =>
    let (acc, seen) := namesOfExpr d (acc.push n) seen
    let (acc, seen) := namesOfExpr v acc seen
    namesOfExpr b acc seen
  | .app f a => let (acc, seen) := namesOfExpr f acc seen; namesOfExpr a acc seen
  | .mdata _ x => namesOfExpr x acc seen
  | .proj _ _ x => namesOfExpr x acc seen
  | .const n _ => (acc.push n, seen)
  | _ => (acc, seen)

def constNames (ci : ConstantInfo) : Array Name := Id.run do
  let mut acc : Array Name := #[ci.name] ++ ci.levelParams.toArray
  let mut seen : Std.HashSet USize := {}
  (acc, seen) := namesOfExpr ci.type acc seen
  if let some v := ci.value? (allowOpaque := true) then
    (acc, seen) := namesOfExpr v acc seen
  return acc

/-- The macro scopes and quotation contexts of the hygienic names among `ns`
(`Name.hasMacroScopes`, `extractMacroScopes`, `Init/Prelude.lean`). -/
def hygieneJson (ns : Array Name) : Json := Id.run do
  let mut maxScope : Nat := 0
  let mut count : Nat := 0
  let mut ctxs : Array String := #[]
  for n in ns do
    if n.hasMacroScopes then
      count := count + 1
      let v := extractMacroScopes n
      for s in v.scopes do maxScope := max maxScope s
      let c := toString v.ctx
      unless ctxs.contains c do ctxs := ctxs.push c
  return Json.mkObj [("hygienic_names", toJson count), ("max_macro_scope", toJson maxScope),
    ("contexts", toJson (ctxs.qsort (· < ·)))]

def runCmdM (ictx : Parser.InputContext) (st : Lean.Elab.Command.State) (x : Lean.Elab.Command.CommandElabM α) : IO α := do
  let ctx : Lean.Elab.Command.Context := {
    fileName := ictx.fileName
    fileMap := ictx.fileMap
    snap? := none
    cancelTk? := none }
  match ← EIO.toIO' ((x ctx).run st) with
  | .ok (a, _) => pure a
  | .error e => throw (IO.userError (← e.toMessageData.toString))

/-- The record of one macro expansion: syntax kind, range, the macro declaration and whether it
is in the file's environment (a `builtin_macro` is not) and in which module. -/
def expansionJson (env : Environment) (via : String) (stx : Syntax) (decl : Option Name) (ok : Bool) : Json :=
  let range := match stx.getPos? (canonicalOnly := false), stx.getTailPos? (canonicalOnly := false) with
    | some a, some b => toJson #[a.byteIdx, b.byteIdx]
    | _, _ => Json.null
  let declJ := match decl with
    | some d => Json.mkObj [("name", Json.str (nameKey d)), ("inEnv", toJson (env.contains d)),
        ("module", match env.getModuleIdxFor? d with
          | some i => Json.str (nameKey (env.header.moduleNames[i.toNat]!))
          | none => Json.null)]
    | none => Json.null
  Json.mkObj [("via", Json.str via), ("kind", Json.str (nameKey stx.getKind)), ("range", range),
    ("original", toJson (stx.getHeadInfo matches .original ..)), ("decl", declJ), ("expansionOk", toJson ok)]

/-- Every macro expansion of a command's info tree, in preorder:
* a `MacroExpansionInfo` (terms and commands, `withMacroExpansion`), with the macro declaration
  Lean's expander picks for the input (`expandMacroImpl?`, `Lean/Elab/Util.lean:160`; `null` when
  no macro of the kind applies, for example when an elaborator recorded the expansion itself);
  `via` = `"macroExpansionInfo"`;
* a `TacticInfo` whose `elaborator` is a `macroAttribute` entry of the tactic's kind: tactic macros
  record no `MacroExpansionInfo`; `evalTactic` runs each macro under
  `withReader ({ · with elaborator := m.declName })` and `withTacticInfoContext`
  (`Lean/Elab/Tactic/Basic.lean:268-276`); `via` = `"tacticInfo"`. -/
def macroExpansions (ictx : Parser.InputContext) (st : Lean.Elab.Command.State) (tree? : Option InfoTree) :
    IO (Array Json) := do
  let some tree := tree? | return #[]
  let env := st.env
  let items := tree.foldInfo (init := (#[] : Array (Sum MacroExpansionInfo TacticInfo))) fun _ info acc =>
    match info with
    | .ofMacroExpansionInfo mei => acc.push (.inl mei)
    | .ofTacticInfo ti =>
      if (macroAttribute.getEntries env ti.stx.getKind).any (·.declName == ti.elaborator) then acc.push (.inr ti)
      else acc
    | _ => acc
  let mut out := #[]
  for it in items do
    match it with
    | .inl mei =>
      let r ← try runCmdM ictx st (Lean.Elab.liftMacroM (expandMacroImpl? env mei.stx))
        catch _ => pure none
      let (decl, ok) := match r with
        | some (d, .ok _) => (some d, true)
        | some (d, .error _) => (some d, false)
        | none => (none, false)
      out := out.push (expansionJson env "macroExpansionInfo" mei.stx decl ok)
    | .inr ti => out := out.push (expansionJson env "tacticInfo" ti.stx (some ti.elaborator) true)
  return out

/-- The macro calls of one command (`LD.MacroCalls`), in call order, each as
`{decl, kind, range, original, status, inInfoTree}`: `decl` as in `expansionJson` plus `builtin`;
`status` `ok` / `unsupported` (the macro declined) / `error`; `inInfoTree` is true for an `ok` call
that one of the command's recorded expansions (`exps`, same kind, declaration and range) accounts
for, each expansion used once, in order. A call that is `ok` and not in the info tree was made in an
alternative Lean undid (or by a probe that keeps no info, such as `expandMacros`). Also the number
of recorded expansions that no call accounts for (an elaborator recorded the expansion itself, or a
macro of the file itself, which `LD.MacroCalls` does not wrap). -/
def callsJson (env : Environment) (exps : Array Json) (cs : Array LD.MacroCalls.CallRec) : Array Json × Nat := Id.run do
  let keyOf (kind : String) (decl : String) (range : Json) : String := s!"{kind}|{decl}|{range.compress}"
  let mut avail : Std.HashMap String Nat := {}
  for e in exps do
    let kind := (e.getObjValAs? String "kind").toOption.getD ""
    let decl := match e.getObjVal? "decl" with
      | .ok d => (d.getObjValAs? String "name").toOption.getD ""
      | .error _ => ""
    let range := (e.getObjVal? "range").toOption.getD Json.null
    let k := keyOf kind decl range
    avail := avail.insert k (avail.getD k 0 + 1)
  let mut out := #[]
  for c in cs do
    let range := match c.pos?, c.tail? with
      | some a, some b => toJson #[a, b]
      | _, _ => Json.null
    let k := keyOf (nameKey c.kind) (nameKey c.decl) range
    let inTree := c.status == "ok" && avail.getD k 0 > 0
    if inTree then avail := avail.insert k (avail.getD k 0 - 1)
    let declJ := Json.mkObj [("name", Json.str (nameKey c.decl)), ("inEnv", toJson (env.contains c.decl)),
      ("builtin", toJson c.builtin),
      ("module", match env.getModuleIdxFor? c.decl with
        | some i => Json.str (nameKey (env.header.moduleNames[i.toNat]!))
        | none => Json.null)]
    out := out.push (Json.mkObj [("decl", declJ), ("kind", Json.str (nameKey c.kind)), ("range", range),
      ("original", toJson c.original), ("status", Json.str c.status), ("inInfoTree", toJson inTree)])
  let infoOnly := avail.fold (fun n _ v => n + v) 0
  return (out, infoOnly)

def ppConst (ictx : Parser.InputContext) (st : Lean.Elab.Command.State) (c : Name) : IO Json := do
  try
    let (sig, ty) ← runCmdM ictx st <| Lean.Elab.Command.liftTermElabM do
      let sig ← PrettyPrinter.ppSignature c
      let some ci := (← getEnv).find? c | throwError "unknown constant {c}"
      let ty ← Meta.ppExpr ci.type
      return (toString sig.fmt, toString ty)
    return Json.mkObj [("signature", Json.str sig), ("type", Json.str ty)]
  catch e => return Json.mkObj [("error", Json.str (toString e))]

/-- The identifiers of the `declId` nodes of a command (`Lean.Parser.Command.declId`, first
child), in source order. -/
partial def declIds (stx : Syntax) : Array Name :=
  go stx #[]
where
  go (s : Syntax) (acc : Array Name) : Array Name :=
    if s.getKind == ``Lean.Parser.Command.declId then acc.push s[0].getId
    else s.getArgs.foldl (fun a c => go c a) acc

/-- The quotation-context hints Lean derives for a command, as the `UInt32` start index of the
probe in `withInitQuotContext` (`Lean/Elab/Command.lean:894`): the command text
(`elabCommandTopLevel`, `:930`), the names of a mutual block (`MutualDef.lean:1575`, `hash` of the
`Array Name` of the `declId`s) and a single declaration name (`Declaration.lean:172`). -/
def quotHints (text? : Option String) (stx : Syntax) : Json :=
  let ids := declIds stx
  Json.mkObj [
    ("text", match text? with | some t => toJson (hash t).toUInt32.toNat | none => Json.null),
    ("declIdArray", if ids.isEmpty then Json.null else toJson (hash ids).toUInt32.toNat),
    ("declIds", toJson (ids.map fun n => Json.mkObj [("name", Json.str (nameKey n)),
      ("hint", toJson (hash n).toUInt32.toNat)]))]

/-! ## The run -/

def localNames (env : Environment) : IO (Array Name) := do
  return (← env.getLocalConstantInfos).map (·.name)

def run (src out : System.FilePath) (mainModule? : Option Name) (extra : Array (Name × DataValue))
    (async : Bool) (recordCalls : Bool) : IO UInt32 := do
  let t0 ← IO.monoNanosNow
  let input ← IO.FS.readFile src
  let fm := FileMap.ofString input
  let ictx := Parser.mkInputContext input src.toString
  let (header, pstate, hmsgs) ← Parser.parseHeader ictx
  let mut opts : Options := ({} : Options).setBool `Elab.async async
  for (n, v) in extra do opts := opts.insert n v
  if opts.getBool `Elab.async async != async then
    IO.eprintln "-D Elab.async contradicts --async"
    return 2
  unsafe enableInitializersExecution
  let modName := mainModule?.getD ((src.fileStem.getD "Fixture").toName)
  let (env0, msgs0) ← processHeader header opts hmsgs ictx (leakEnv := true) (mainModule := modName)
  -- the macro-call log (async false only, see `LD.MacroCalls`)
  let callLog ← LD.MacroCalls.Log.new
  let calls := recordCalls && !async
  let (envRun, wrappedTable, wrappedScoped) :=
    if calls then LD.MacroCalls.install callLog env0 else (env0, 0, 0)
  let st0 := Lean.Elab.Command.mkState envRun msgs0 opts
  let t1 ← IO.monoNanosNow
  let first ← Language.Lean.processCommands ictx pstate st0 none
  -- collect the command snapshots, and wait for everything elaboration started (messages and
  -- info trees of every snapshot below each command) before the log is closed: the recording
  -- below (`macroExpansions` re-runs `expandMacroImpl?`) must not add calls
  let mut snaps : Array Language.Lean.CommandParsedSnapshot := #[]
  let mut cur := first.get
  repeat
    snaps := snaps.push cur
    match cur.nextCmdSnap? with
    | some t => cur := t.task.get
    | none => break
  for snap in snaps do
    let _ := snap.elabSnap.resultSnap.get
    let _ := snap.elabSnap.infoTreeSnap.get
    let _ := (Language.toSnapshotTree snap.elabSnap).getAll
  callLog.active.set false
  let allCalls ← callLog.calls.get
  let t2 ← IO.monoNanosNow
  let stem := (src.fileStem.getD "file")
  IO.FS.createDirAll out
  let exportPath := out / s!"{stem}.export.ndjson"
  let hExport ← IO.FS.Handle.mk exportPath .write
  let stdout ← IO.getStdout
  let _ ← IO.setStdout (IO.FS.Stream.ofHandle hExport)
  IO.println (Json.mkObj [("meta", Json.mkObj [
    ("exporter", Json.mkObj [("name", Json.str "lean4export"), ("version", Json.str "3.1.0")]),
    ("format", Json.mkObj [("version", Json.str "3.1.0")]),
    ("lean", Json.mkObj [("version", Json.str versionString), ("githash", Json.str githash)])])]).compress
  let pools ← IO.mkRef ({ le := {}, tab := { skipImported := true } } : Pools)
  -- `LeanExport.initState` options: mdata kept, unsafe not exported
  let _ ← onEnv env0 pools (liftM (LeanExport.initState env0 ["--export-mdata"] : LeanExport.M Unit))
  let regTables ← registryTables
  let tables := fixedTables ++ extraTables ++ regTables
  let mut lines : Array String := #[]
  let mut exportLine : Nat := 1
  let mut before := st0
  let mut beforeNames ← localNames env0
  let mut beforeTables : Array (String × String) := #[]
  let mut sumConsts := 0
  let mut sumExcluded := 0
  -- each call belongs to the command whose source range holds its position
  let cmdRanges : Array (Option (Nat × Nat)) := snaps.map fun s =>
    match s.stx.getPos?, s.stx.getTailPos? with
    | some a, some b => some (a.byteIdx, b.byteIdx)
    | _, _ => none
  let callsOf (k : Nat) : Array LD.MacroCalls.CallRec := allCalls.filter fun c =>
    match c.pos?, cmdRanges[k]? with
    | some p, some (some (a, b)) => a ≤ p && p ≤ b
    | _, _ => false
  let unattributed := allCalls.filter fun c =>
    match c.pos? with
    | some p => !cmdRanges.any fun r => match r with | some (a, b) => a ≤ p && p ≤ b | none => false
    | none => true
  let mut sumInfoOnly := 0
  for h : k in [0:snaps.size] do
    let snap := snaps[k]
    let after := snap.elabSnap.resultSnap.get.cmdState
    let env := after.env
    let modJ ← onEnv env pools (jn modName)
    -- constants
    let afterNames ← localNames env
    let seenBefore : NameHashSet := beforeNames.foldl (·.insert ·) {}
    let added := afterNames.filter (!seenBefore.contains ·)
    let mut cjs : Array Json := #[]
    let mut hygNames : Array Name := #[]
    let mut ppJs : Array Json := #[]
    for c in added do
      let some ci := env.find? c | continue
      let ex := exclusion ci
      if ex.isSome then sumExcluded := sumExcluded + 1
      cjs := cjs.push (Json.mkObj [("name", ← onEnv env pools (jn c)), ("text", Json.str (nameKey c)),
        ("kind", Json.str (kindStr ci)),
        ("excluded", match ex with | some r => Json.str r | none => Json.null)])
      hygNames := hygNames ++ constNames ci
      ppJs := ppJs.push ((← ppConst ictx after c).setObjVal! "name" (Json.str (nameKey c)))
    sumConsts := sumConsts + added.size
    for c in added do onEnv env pools (dumpConstantE c)
    -- tables
    let tl ← tableLines env tables modJ pools
    let newRecs := multisetDiff beforeTables tl
    hExport.flush
    let exportEnd := (← IO.FS.lines exportPath).size + 1
    -- messages
    let mut mjs : Array Json := #[]
    for m in snap.diagnostics.msgLog.toList do mjs := mjs.push (← msgJson fm "parse" m)
    for s in (Language.toSnapshotTree snap.elabSnap).getAll do
      for m in s.diagnostics.msgLog.toList do mjs := mjs.push (← msgJson fm "elab" m)
    -- quotation context
    let stx := snap.stx
    let ss? := stx.getSubstring? (withLeading := false) (withTrailing := false)
    let qtext := ss?.map (·.toString.trimAscii.copy)
    let newCtx := after.usedQuotCtxts.toList.filter (!before.usedQuotCtxts.contains ·)
    let tree? := snap.elabSnap.infoTreeSnap.get.infoTree?
    let mexp ← macroExpansions ictx after tree?
    let (callJs, infoOnly) := callsJson env mexp (callsOf k)
    sumInfoOnly := sumInfoOnly + infoOnly
    let range := match stx.getPos?, stx.getTailPos? with
      | some a, some b => toJson #[a.byteIdx, b.byteIdx]
      | _, _ => Json.null
    lines := lines.push (Json.mkObj [
      ("rec", Json.str "command"), ("cmd", toJson k), ("kind", Json.str (nameKey stx.getKind)),
      ("range", range), ("mainModule", Json.str (nameKey modName)),
      ("quotText", match qtext with | some t => Json.str t | none => Json.null),
      ("quotHint", match qtext with | some t => Json.str (toString (hash t)) | none => Json.null),
      ("quotHintIndices", quotHints qtext stx),
      ("quotContextsAdded", toJson (newCtx.map nameKey)),
      ("nextMacroScope", toJson #[before.nextMacroScope, after.nextMacroScope]),
      ("hygiene", hygieneJson hygNames),
      ("constants", Json.arr cjs), ("exportLines", toJson #[exportLine, exportEnd]),
      ("tables", Json.arr (newRecs.map fun (t, r) => Json.mkObj [("table", Json.str t),
        ("record", (Json.parse r).toOption.getD (Json.str r))])),
      ("messages", Json.arr mjs), ("macroExpansions", Json.arr mexp),
      ("macroCalls", if calls then Json.arr callJs else Json.null),
      ("macroExpansionsWithoutCall", if calls then toJson infoOnly else Json.null),
      ("pp", Json.arr ppJs)]).compress
    exportLine := exportEnd
    before := after
    beforeNames := afterNames
    beforeTables := tl
  let _ ← IO.setStdout stdout
  hExport.flush
  -- the total, independently of the per-command differences: what `lean -o` would write
  let mdTotal ← mkModuleData before.env .private
  let t3 ← IO.monoNanosNow
  lines := lines.push (Json.mkObj [("rec", Json.str "summary"), ("file", Json.str (src.fileName.getD "")),
    ("mainModule", Json.str (nameKey modName)), ("lean", Json.str versionString),
    ("options", Json.str (toString opts)), ("elabAsync", toJson async),
    ("macroCallsRecorded", toJson calls),
    ("macroEntriesWrapped", Json.mkObj [("table", toJson wrappedTable), ("scoped", toJson wrappedScoped)]),
    ("macroCalls", toJson allCalls.size),
    ("macroCallsUnattributed", toJson unattributed.size),
    ("macroExpansionsWithoutCall", if calls then toJson sumInfoOnly else Json.null),
    ("commands", toJson snaps.size),
    ("constantsPerCommandSum", toJson sumConsts), ("excluded", toJson sumExcluded),
    ("moduleDataConstants", toJson mdTotal.constNames.size),
    ("moduleDataConstantNames", toJson ((mdTotal.constNames.map nameKey).qsort (· < ·))),
    ("headerMessages", Json.arr (← msgs0.toList.toArray.mapM (msgJson fm "header")))]).compress
  writeLines (out / s!"{stem}.commands.jsonl") lines
  -- the timings go to stdout only, so that two runs write the same files
  IO.println s!"FILE\t{stem}\tasync={async}\tcommands={snaps.size}\tconstants={sumConsts}\tmoduleData={mdTotal.constNames.size}\texcluded={sumExcluded}\tmacroCalls={allCalls.size}\tunattributed={unattributed.size}\tseconds import={(t1 - t0).toFloat / 1e9} elaborate={(t2 - t1).toFloat / 1e9} record={(t3 - t2).toFloat / 1e9}"
  return 0

end LD.File
