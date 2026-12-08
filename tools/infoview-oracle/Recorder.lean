/-
infoview-oracle recorder: what real Lean shows in the infoview, per tactic step, for one file.

usage: lean --run Recorder.lean <file.lean> [<terms.jsonl>]
       (LEAN_SYSROOT must name the toolchain when `lean` is a wrapper; `regen.sh` sets it)

The file is elaborated by Lean's own frontend loop (`Lean.Elab.IO.processCommands`) with info trees
enabled and `Elab.async false`. Every command's info tree is walked: every `TacticInfo` node becomes
one `step` line (with the cursor positions where `InfoTree.goalsAt?`, the server's rule, shows it),
every tactic-category syntax node of the source one `tactic` line, every message one `msg` line,
besides one line per declaration or command and a closing `summary`. The output format is specified
in `README.md` next to this file; it is JSON lines, one record per line, keys in a fixed order.
Exit 3 (with a line on stderr) when an invariant of the recording does not hold.

One file per process: an imported environment is never freed.
-/
import Lean
open Lean Elab Meta Widget

namespace InfoviewOracle

/-- Format version of the records; bump it when a field changes meaning. -/
def formatVersion : Nat := 1

/-! ## JSON with keys in insertion order -/

inductive J where
  | null
  | bool (b : Bool)
  | num (n : Nat)
  | str (s : String)
  | arr (xs : Array J)
  | obj (kvs : Array (String × J))
  deriving Inhabited

partial def J.render : J → String
  | .null => "null"
  | .bool b => if b then "true" else "false"
  | .num n => toString n
  | .str s => "\"" ++ Json.escape s ++ "\""
  | .arr xs => "[" ++ ",".intercalate (xs.toList.map J.render) ++ "]"
  | .obj kvs =>
    "{" ++ ",".intercalate (kvs.toList.map fun (k, v) => "\"" ++ Json.escape k ++ "\":" ++ v.render) ++ "}"

def optStr : Option String → J
  | some s => .str s
  | none => .null

def optNat : Option Nat → J
  | some n => .num n
  | none => .null

/-! ## Positions -/

/-- The source as Lean's frontend reads it: `crlfToLf` of the file (Lean's parser and server
work on that text; a CRLF file keeps its logical lines and columns). Every byte offset the
records print is mapped back to the file's own bytes with `Src.raw`. -/
structure Src where
  input : String
  bytes : ByteArray
  fileMap : FileMap
  /-- The offsets, in `input`, of the line feeds whose carriage return `crlfToLf` removed. -/
  crs : Array Nat := #[]

/-- The offset in the file of offset `n` of the normalized text (a position at a line feed
that lost its carriage return maps to the carriage return: the end of the line's text). -/
def Src.raw (src : Src) (n : Nat) : Nat :=
  n + (src.crs.filter (· < n)).size

/-- The size of the file in bytes. -/
def Src.rawSize (src : Src) : Nat :=
  src.bytes.size + src.crs.size

/-- The offsets, in `crlfToLf raw`, of the line feeds that followed a carriage return. -/
def crlfPositions (raw : String) : Array Nat := Id.run do
  let bs := raw.toUTF8
  let mut out := #[]
  let mut removed := 0
  for i in [0:bs.size] do
    if bs.get! i == 13 && i + 1 < bs.size && bs.get! (i + 1) == 10 then
      out := out.push (i - removed)
      removed := removed + 1
  return out

def Src.text (src : Src) (s e : String.Pos.Raw) : String :=
  String.Pos.Raw.extract src.input s e

def lspJ (src : Src) (p : String.Pos.Raw) : J :=
  let l := src.fileMap.utf8PosToLspPos p
  .obj #[("line", .num l.line), ("character", .num l.character)]

/-- A range as UTF-8 byte offsets `[start, end)` and as 0-based line / UTF-16 column. -/
def rangeJ (src : Src) (s e : String.Pos.Raw) : J :=
  .obj #[("byte", .arr #[.num (src.raw s.byteIdx), .num (src.raw e.byteIdx)]),
    ("start", lspJ src s), ("end", lspJ src e)]

/-- Byte offsets that start a UTF-8 character, plus the end of the input. -/
def charStarts (src : Src) (lo hi : Nat) : Array Nat := Id.run do
  let mut out := #[]
  for b in [lo:hi] do
    if b < src.bytes.size then
      let byte := src.bytes.get! b
      if byte &&& 0xC0 != 0x80 then out := out.push b
  if hi == src.bytes.size then out := out.push hi
  return out

/-! ## Projected tree of tactic nodes -/

/-- A `TacticInfo` node with its surrounding context and its nearest `TacticInfo` descendants. -/
inductive PNode where
  | mk (ctx : ContextInfo) (info : Info) (ti : TacticInfo) (children : Array PNode)

structure Walk where
  holes : Nat := 0
  parentDecls : Array Name := #[]

partial def project (ctx? : Option ContextInfo) : InfoTree → StateM Walk (Array PNode)
  | .context c t => do
    if let .parentDeclCtx n := c then
      modify fun w => if w.parentDecls.contains n then w else { w with parentDecls := w.parentDecls.push n }
    project (c.mergeIntoOuter? ctx?) t
  | .node i cs => do
    match ctx? with
    | none => return #[]
    | some ctx =>
      let inner := i.updateContext? ctx?
      let mut kids := #[]
      for c in cs.toArray do
        kids := kids ++ (← project inner c)
      match i with
      | .ofTacticInfo ti => return #[.mk ctx i ti kids]
      | _ => return kids
  | .hole _ => do
    modify fun w => { w with holes := w.holes + 1 }
    return #[]

/-- A numbered tactic node. -/
structure Step where
  id : Nat
  parent : Option Nat
  path : Array Nat
  depth : Nat
  cmd : Nat
  ctx : ContextInfo
  info : Info
  ti : TacticInfo

partial def number (cmd : Nat) (parent : Option Nat) (path : Array Nat) (nodes : Array PNode)
    : StateM (Array Step) Unit := do
  let mut i := 0
  for n in nodes do
    let .mk ctx info ti kids := n
    let id := (← get).size
    let p := path.push i
    modify (·.push { id, parent, path := p, depth := path.size, cmd, ctx, info, ti })
    number cmd (some id) p kids
    i := i + 1

def Step.pos? (s : Step) : Option String.Pos.Raw := s.info.pos?
def Step.tailPos? (s : Step) : Option String.Pos.Raw := s.info.tailPos?
def Step.canonical (s : Step) : Bool := s.pos?.isSome && s.tailPos?.isSome

private unsafe def tiAddrImpl (ti : TacticInfo) : USize := ptrAddrUnsafe ti

/-- Object identity of a `TacticInfo`: `goalsAt?` returns the very objects of the tree that the
projection walked, so a result is matched to its step by address, not by a description. -/
@[implemented_by tiAddrImpl] opaque tiAddr (ti : TacticInfo) : USize

/-! ## Written tactics

A written tactic is a node of the command's own syntax (canonical position) whose kind belongs to the
`tactic` syntax category: the elements of tactic sequences, both operands of `<;>`, the bodies of `·`,
`case`, `next`, `first`, `try`, `repeat`, `all_goals`, `any_goals`, the tactics of a `by` nested in a
term, and so on. Nesting is syntactic containment. A written tactic is linked to the `TacticInfo`
nodes that ran it (same kind, same canonical range, outermost such node per run). -/

structure WTac where
  id : Nat
  parent : Option Nat
  path : Array Nat
  cmd : Nat
  stx : Syntax
  start : String.Pos.Raw
  stop : String.Pos.Raw

/-- Whether a step on the ancestor chain starting at `a?` is already a run of written tactic `wid`
(then the step at hand is an inner node of that run, for example a macro expansion attempt). -/
partial def ancestorRuns (steps : Array Step) (runOf : Array (Option Nat)) (wid : Nat) :
    Option Nat → Bool
  | none => false
  | some a => runOf[a]?.join == some wid || ancestorRuns steps runOf wid ((steps[a]?).bind (·.parent))

/-- Pre-order walk of a command's syntax; returns the next sibling index under `parent`. -/
partial def collectW (kinds : Parser.SyntaxNodeKindSet) (cmd : Nat) (parent : Option Nat)
    (path : Array Nat) (stx : Syntax) (sib : Nat) : StateM (Array WTac) Nat := do
  let isTac := match stx with
    | .node _ k _ => kinds.contains k
    | _ => false
  match isTac, stx.getPos? (canonicalOnly := true), stx.getTailPos? (canonicalOnly := true) with
  | true, some p, some e =>
    let id := (← get).size
    let myPath := path.push sib
    modify (·.push { id, parent, path := myPath, cmd, stx, start := p, stop := e })
    let mut c := 0
    for a in stx.getArgs do
      c ← collectW kinds cmd (some id) myPath a c
    return sib + 1
  | _, _, _ =>
    let mut c := sib
    for a in stx.getArgs do
      c ← collectW kinds cmd parent path a c
    return c

/-! ## Goals -/

/-- Goal numbers: dense per file, in order of first appearance; equal number = same metavariable. -/
abbrev GoalNumbers := Std.HashMap MVarId Nat

def goalNo (ref : IO.Ref GoalNumbers) (g : MVarId) : IO Nat := do
  let m ← ref.get
  match m[g]? with
  | some n => return n
  | none =>
    let n := m.size
    ref.set (m.insert g n)
    return n

def goalJ (no : Nat) (g : MVarId) : MetaM J := do
  let ig ← goalToInteractive g
  let hyps := ig.hyps.map fun h => Id.run do
    let mut kv : Array (String × J) := #[("names", .arr (h.names.map J.str)), ("type", .str h.type.stripTags)]
    if let some v := h.val? then kv := kv.push ("value", .str v.stripTags)
    if h.isInstance? == some true then kv := kv.push ("instance", .bool true)
    if h.isType? == some true then kv := kv.push ("is_type", .bool true)
    return J.obj kv
  let names := ig.hyps.foldl (fun acc h => acc ++ h.names) #[]
  return .obj #[
    ("goal", .num no),
    ("user_name", optStr ig.userName?),
    ("hyp_names", .arr (names.map J.str)),
    ("hyps", .arr hyps),
    ("target", .str ig.type.stripTags),
    ("pretty", .str (toString ig.pretty))]

def goalsJ (ref : IO.Ref GoalNumbers) (ctx : ContextInfo) (mctx : MetavarContext) (gs : List MVarId)
    : IO J := do
  let nos ← gs.mapM (goalNo ref)
  let ci := { ctx with mctx }
  try
    let js ← ci.runMetaM {} do
      (gs.zip nos).toArray.mapM fun (g, n) => goalJ n g
    return .arr js
  catch e =>
    return .obj #[("print_error", .str (toString e))]

/-! ## Commands and declarations -/

partial def findDeclId (stx : Syntax) (depth : Nat := 0) : Option Syntax :=
  if stx.isOfKind ``Lean.Parser.Command.declId then some stx
  else if depth ≥ 3 then none
  else stx.getArgs.findSome? (findDeclId · (depth + 1))

def lastComponent (n : Name) : String :=
  match n with
  | .str _ s => s
  | _ => toString n

/-! ## Messages -/

structure Msg where
  id : Nat
  severity : String
  start : String.Pos.Raw
  stop : String.Pos.Raw
  displayStop : String.Pos.Raw
  text : String
  unsolvedGoals : Bool
  silent : Bool

def severityStr : MessageSeverity → String
  | .error => "error"
  | .warning => "warning"
  | .information => "information"

/-! ## Term information (the `<name>.terms.jsonl` records; format in `README.md`)

What the server's term features read from the info tree: binders (`TermInfo` with `isBinder`), the
local context of every written term (`TermInfo.lctx`), and the references, computed by the server's own
`Lean.Server.findModuleRefs` (the function behind go-to-definition and find-references). Only syntax
with an original position counts (as in `findReferences`). -/

/-- Format version of the term records; bump it when a field changes meaning. -/
def termsFormatVersion : Nat := 1

/-- Byte range of a syntax node with an original position. -/
def canonRange? (stx : Syntax) : Option (Nat × Nat) :=
  match stx.getPos? (canonicalOnly := true), stx.getTailPos? (canonicalOnly := true) with
  | some p, some e => some (p.byteIdx, e.byteIdx)
  | _, _ => none

/-- Ranges whose binders are pattern variables: the patterns of a `match` alternative (also the
alternatives of an equation-style definition and of `fun | …`), an anonymous constructor or tuple
written as a `fun` binder, and the pattern of `let ⟨…⟩ := …`. -/
partial def patternRanges (stx : Syntax) (acc : Array (Nat × Nat)) : Array (Nat × Nat) := Id.run do
  let mut acc := acc
  let k := stx.getKind
  if k == ``Lean.Parser.Term.matchAlt then
    if let some r := canonRange? stx[1] then acc := acc.push r
  else if k == ``Lean.Parser.Term.basicFun then
    for b in stx[0].getArgs do
      if b.isOfKind ``Lean.Parser.Term.anonymousCtor || b.isOfKind ``Lean.Parser.Term.tuple then
        if let some r := canonRange? b then acc := acc.push r
  else if k == ``Lean.Parser.Term.letPatDecl then
    if let some r := canonRange? stx[0] then acc := acc.push r
  for a in stx.getArgs do
    acc := patternRanges a acc
  return acc

/-- The names of a local context as the infoview shows them (`sanitizeNames`: inaccessible names
with `✝`), implementation details (auxiliary declarations, …) left out, in context order. -/
def lctxNames (lctx : LocalContext) : Array String :=
  let lctx := (lctx.sanitizeNames.run' { options := {} })
  lctx.foldl (init := #[]) fun acc d =>
    if d.isImplementationDetail then acc else acc.push (toString d.userName)

/-- The displayed name of the local `id` in `lctx`. -/
def localName (lctx : LocalContext) (id : FVarId) : Option String :=
  let lctx := (lctx.sanitizeNames.run' { options := {} })
  (lctx.find? id).map (toString ·.userName)

structure TermsAcc where
  /-- (start, end, name, kind, type) of every binder. -/
  binders : Array (Nat × Nat × String × String × Option String) := #[]
  /-- (start, end, syntax kind, names in scope) of every written non-binder term. -/
  scopes : Array (Nat × Nat × String × Array String) := #[]

/-- Collects the binders and scopes of one info tree. -/
def collectTerms (tree : InfoTree) (acc : IO.Ref TermsAcc) : IO Unit :=
  tree.visitM' (m := IO) (postNode := fun ci info _ => do
    let .ofTermInfo ti := info | return
    unless info.stx.getHeadInfo matches .original .. do return
    let some (s, e) := canonRange? info.stx | return
    if ti.isBinder then
      match ti.expr with
      | .fvar id =>
        -- the auxiliary local of a declaration's own name (recursion) is an implementation detail
        if (ti.lctx.find? id).any (·.isImplementationDetail) then return
        let name := (localName ti.lctx id).getD "?"
        let ty ← (try
            some <$> ci.runMetaM ti.lctx (do
              let t ← instantiateMVars (← inferType ti.expr)
              return toString (← ppExpr t))
          catch _ => pure none)
        acc.modify fun a => { a with binders := a.binders.push (s, e, name, "local", ty) }
      | .const n _ =>
        acc.modify fun a => { a with binders := a.binders.push (s, e, toString n, "const", none) }
      | _ => pure ()
    else
      acc.modify fun a =>
        { a with scopes := a.scopes.push (s, e, toString info.stx.getKind, lctxNames ti.lctx) })

/-- Writes the term records of the file to `out`. `cmdOf b` is the command holding byte `b`;
`inTactic s e` says whether `[s, e)` lies inside a written tactic. -/
def writeTerms (out : String) (file : String) (src : Src) (trees : Array InfoTree)
    (cmds : Array Syntax) (cmdName : Array J) (mainModule : Name)
    (tacRanges : Array (Nat × Nat)) : IO Unit := do
  let h ← IO.FS.Handle.mk out .write
  let put (j : J) : IO Unit := h.putStrLn j.render
  let cmdStart (i : Nat) : Nat := ((cmds[i]!.getPos? (canonicalOnly := false)).getD 0).byteIdx
  let cmdOf (b : Nat) : Nat := Id.run do
    let mut c := 0
    for i in [0:cmds.size] do
      if cmdStart i ≤ b then c := i
    return c
  let inTactic (s e : Nat) : Bool := tacRanges.any fun (ts, te) => ts ≤ s && e ≤ te
  let pats := cmds.foldl (fun acc c => patternRanges c acc) #[]
  let isPattern (s e : Nat) : Bool := pats.any fun (ps, pe) => ps ≤ s && e ≤ pe
  let pos (b : Nat) : String.Pos.Raw := ⟨b⟩
  let acc ← IO.mkRef ({} : TermsAcc)
  for t in trees do
    collectTerms t acc
  let a ← acc.get
  put <| .obj #[("rec", .str "file"), ("format", .num termsFormatVersion),
    ("file", .str ((System.FilePath.mk file).fileName.getD file)), ("lean", .str Lean.versionString),
    ("bytes", .num src.rawSize)]
  -- binders: one per range and name
  let mut seenB : Std.HashSet String := {}
  let mut binders : Array (Nat × Nat × String × String × Option String) := #[]
  for b@(s, e, n, k, _) in a.binders do
    let key := s!"{s}|{e}|{n}|{k}"
    unless seenB.contains key do
      seenB := seenB.insert key
      binders := binders.push b
  binders := binders.qsort fun (s1, e1, _) (s2, e2, _) => s1 < s2 || (s1 == s2 && e1 < e2)
  let mut nLocalB := 0
  let mut nPat := 0
  for (s, e, n, k, ty) in binders do
    let c := cmdOf s
    let pat := k == "local" && isPattern s e
    if k == "local" then nLocalB := nLocalB + 1
    if pat then nPat := nPat + 1
    put <| .obj #[("rec", .str "binder"), ("cmd", .num c), ("decl", cmdName[c]!), ("name", .str n),
      ("kind", .str k), ("range", rangeJ src (pos s) (pos e)), ("pattern", .bool pat),
      ("in_tactic", .bool (inTactic s e)), ("type", optStr ty)]
  -- scopes: one per range and list of names (several lists at one range are kept, and counted)
  let mut seenS : Std.HashSet String := {}
  let mut scopes : Array (Nat × Nat × String × Array String) := #[]
  for sc@(s, e, _, names) in a.scopes do
    let key := s!"{s}|{e}|{names}"
    unless seenS.contains key do
      seenS := seenS.insert key
      scopes := scopes.push sc
  scopes := scopes.qsort fun (s1, e1, _, n1) (s2, e2, _, n2) =>
    s1 < s2 || (s1 == s2 && (e1 < e2 || (e1 == e2 && toString n1 < toString n2)))
  let mut multi := 0
  let mut prev : Option (Nat × Nat) := none
  for (s, e, k, names) in scopes do
    if prev == some (s, e) then multi := multi + 1
    prev := some (s, e)
    let c := cmdOf s
    put <| .obj #[("rec", .str "scope"), ("cmd", .num c), ("decl", cmdName[c]!),
      ("range", rangeJ src (pos s) (pos e)), ("kind", .str k), ("in_tactic", .bool (inTactic s e)),
      ("locals", .arr (names.map J.str))]
  -- references: the server's own computation
  let refs := Lean.Server.findModuleRefs src.fileMap trees
  let mainMod := toString mainModule
  let mut out : Array (Nat × Nat × String × String × Option String × J) := #[]
  for (ident, ri) in refs do
    let (kind, cname) := match ident with
      | .fvar .. => ("local", none)
      | .const m n => if m == mainMod then ("const", some n) else ("", none)
    if kind == "" then continue
    let defJ : J := match ri.definition.bind (·.info.range?) with
      | some r => rangeJ src r.start r.stop
      | none => .null
    for u in ri.usages do
      if let some r := u.info.range? then
        out := out.push (r.start.byteIdx, r.stop.byteIdx, kind, src.text r.start r.stop, cname, defJ)
  out := out.qsort fun (s1, e1, _) (s2, e2, _) => s1 < s2 || (s1 == s2 && e1 < e2)
  let mut nLocalR := 0
  let mut nConstR := 0
  for (s, e, kind, text, cname, defJ) in out do
    if kind == "local" then nLocalR := nLocalR + 1 else nConstR := nConstR + 1
    let c := cmdOf s
    put <| .obj #[("rec", .str "ref"), ("cmd", .num c), ("decl", cmdName[c]!), ("kind", .str kind),
      ("name", .str text), ("const", optStr cname), ("range", rangeJ src (pos s) (pos e)),
      ("in_tactic", .bool (inTactic s e)), ("def", defJ)]
  put <| .obj #[("rec", .str "summary"), ("binders", .num binders.size),
    ("local_binders", .num nLocalB), ("pattern_binders", .num nPat), ("scopes", .num scopes.size),
    ("multi_scope_ranges", .num multi), ("refs", .num out.size), ("local_refs", .num nLocalR),
    ("const_refs", .num nConstR)]
  h.flush

/-! ## Main -/

def emit (j : J) : IO Unit := IO.println j.render

def stepText (src : Src) (s : Step) : String :=
  match s.pos?, s.tailPos? with
  | some p, some e => src.text p e
  | _, _ => (s.ti.stx.reprint.getD "").trimAscii.toString

def run (file : String) (termsOut : Option String := none) : IO UInt32 := do
  initSearchPath (← findSysroot)
  let rawInput ← IO.FS.readFile file
  let input := rawInput.crlfToLf
  let src : Src := { input, bytes := input.toUTF8, fileMap := FileMap.ofString input,
                     crs := crlfPositions rawInput }
  let opts : Options := ({} : Options).setBool `Elab.async false
  let ictx := Parser.mkInputContext input file
  let (header, pstate, hmsgs) ← Parser.parseHeader ictx
  unsafe enableInitializersExecution
  let modName := (System.FilePath.mk file).fileStem.getD "Fixture" |>.toName
  let (env, msgs) ← processHeader header opts hmsgs ictx (leakEnv := true) (mainModule := modName)
  let cmdState := Command.mkState env msgs opts
  let s ← IO.processCommands ictx pstate cmdState
  let fm := src.fileMap
  emit <| .obj #[("rec", .str "file"), ("format", .num formatVersion),
    ("file", .str ((System.FilePath.mk file).fileName.getD file)),
    ("lean", .str Lean.versionString), ("bytes", .num src.rawSize),
    ("lines", .num (fm.positions.size - 1))]
  -- commands, their trees and their tactic nodes
  let trees := s.commandState.infoState.trees.toArray
  let cmds := s.commands
  let mut steps : Array Step := #[]
  let mut holes := 0
  let mut nsStack : List (Bool × Name) := []   -- (is namespace, name)
  let mut cmdDecls : Array (Array Name) := #[]
  -- the trees are those of the top-level command snapshots, one per command, in order
  let treeOf (i : Nat) : Option InfoTree := trees[i]?
  for i in [0:cmds.size] do
    let some t := treeOf i | cmdDecls := cmdDecls.push #[]; continue
    let (nodes, w) := (project none t).run {}
    holes := holes + w.holes
    cmdDecls := cmdDecls.push w.parentDecls
    let ((), st) := (number i none #[] nodes).run steps
    steps := st
  if trees.size != cmds.size then
    emit <| .obj #[("rec", .str "warning"), ("text", .str s!"{trees.size} info trees for {cmds.size} commands")]
  -- messages
  let mut msgs : Array Msg := #[]
  for m in s.commandState.messages.toList do
    let start := fm.ofPosition m.pos
    let stop := fm.ofPosition (m.endPos.getD m.pos)
    let dstop := match m.endPos with
      | some e => if !m.keepFullRange && e.line > m.pos.line then fm.ofPosition { line := m.pos.line + 1, column := 0 } else stop
      | none => start
    let text ← m.data.toString
    msgs := msgs.push {
      id := msgs.size, severity := severityStr m.severity, start := start, stop := stop
      displayStop := dstop, text := text
      unsolvedGoals := m.data.hasTag (· == `Tactic.unsolvedGoals), silent := m.isSilent }
  -- innermost canonical step containing a message's start
  let ownerOf (m : Msg) : Option Nat := Id.run do
    let mut best : Option (Nat × Nat × Nat) := none  -- (width, -depth surrogate, id)
    for st in steps do
      if let (some p, some e) := (st.pos?, st.tailPos?) then
        if p ≤ m.start && m.start < e || (p == e && m.start == p) then
          let w := e.byteIdx - p.byteIdx
          match best with
          | none => best := some (w, st.depth, st.id)
          | some (bw, bd, _) => if w < bw || (w == bw && st.depth > bd) then best := some (w, st.depth, st.id)
    return best.map (·.2.2)
  let owners := msgs.map ownerOf
  -- cursor rule: `goalsAt?` at every character start of every command (to the next command)
  let mut addrToIds : Std.HashMap USize (Array Nat) := {}
  for st in steps do
    let k := tiAddr st.ti
    addrToIds := addrToIds.insert k ((addrToIds.getD k #[]).push st.id)
  -- planted faults for the invariant check below (the run must then exit 3)
  if let some st := steps[0]? then
    match (← IO.getEnv "INFOVIEW_ORACLE_PLANT") with
    | some "ambiguous" => addrToIds := addrToIds.insert (tiAddr st.ti) #[st.id, st.id]
    | some "unmatched" => addrToIds := addrToIds.erase (tiAddr st.ti)
    | _ => pure ()
  let mut before : Array (Array Nat) := Array.replicate steps.size #[]
  let mut after : Array (Array Nat) := Array.replicate steps.size #[]
  let mut multi := 0
  let mut ambiguous := 0
  let mut unmatched := 0
  for i in [0:cmds.size] do
    let some t := treeOf i | continue
    let lo := (cmds[i]!.getPos? (canonicalOnly := false)).getD 0 |>.byteIdx
    let hi := if h : i + 1 < cmds.size then
        ((cmds[i+1].getPos? (canonicalOnly := false)).getD ⟨src.bytes.size⟩).byteIdx
      else src.bytes.size
    for b in charStarts src lo hi do
      let rs := t.goalsAt? fm ⟨b⟩
      if rs.length > 1 then multi := multi + 1
      for r in rs do
        let ids := addrToIds.getD (tiAddr r.tacticInfo) #[]
        if ids.isEmpty then unmatched := unmatched + 1
        if ids.size > 1 then ambiguous := ambiguous + 1
        for id in ids do
          if r.useAfter then after := after.modify id (·.push b)
          else before := before.modify id (·.push b)
  let toIntervals (ps : Array Nat) : J := Id.run do
    let mut out : Array J := #[]
    let mut cur : Option (Nat × Nat) := none
    for b in ps do
      let nxt := (charStarts src (b + 1) (min (b + 5) src.bytes.size)).getD 0 src.bytes.size
      let nxt := if b == src.bytes.size then b else nxt
      -- the end of the file is its own interval `[size, size]` (an interval `[x, y)` holds the
      -- character starts below `y`, so merging it would lose it: a file without a final newline,
      -- whose last tactic is shown at the end of the file, e1 / v14)
      let atEnd := b == src.bytes.size
      match cur with
      | some (s, e) =>
        if e == b && !atEnd then cur := some (s, nxt)
        else out := out.push (.arr #[.num (src.raw s), .num (src.raw e)]); cur := some (b, nxt)
      | none => cur := some (b, nxt)
    if let some (s, e) := cur then out := out.push (.arr #[.num (src.raw s), .num (src.raw e)])
    return .arr out
  -- declarations and other commands
  let mut nDecls := 0
  let mut cmdName : Array J := Array.replicate cmds.size .null
  for i in [0:cmds.size] do
    let cmd := cmds[i]!
    let k := cmd.getKind
    let p := (cmd.getPos? (canonicalOnly := true)).getD 0
    let e := (cmd.getTailPos? (canonicalOnly := true)).getD p
    if k == ``Lean.Parser.Command.namespace then
      nsStack := (true, cmd[1].getId) :: nsStack
    else if k == ``Lean.Parser.Command.section then
      nsStack := (false, .anonymous) :: nsStack
    else if k == ``Lean.Parser.Command.end then
      nsStack := nsStack.drop 1
    if k == ``Lean.Parser.Command.declaration then
      let d := cmd[1]
      let ns := nsStack.foldl (fun acc (isNs, n) => if isNs then n ++ acc else acc) Name.anonymous
      let (name, sel) := match findDeclId d with
        | some di =>
          let id := di[0].getId
          let full := if id.getRoot == `_root_ then id.replacePrefix `_root_ .anonymous else ns ++ id
          let selJ := match di[0].getPos? (canonicalOnly := true), di[0].getTailPos? (canonicalOnly := true) with
            | some a, some b => rangeJ src a b
            | _, _ => .null
          (J.str (toString full), selJ)
        | none => (J.null, J.null)
      nDecls := nDecls + 1
      cmdName := cmdName.set! i name
      emit <| .obj #[("rec", .str "decl"), ("cmd", .num i), ("kind", .str (lastComponent d.getKind)),
        ("name", name), ("elab_names", .arr ((cmdDecls[i]?.getD #[]).map (J.str ∘ toString))),
        ("range", rangeJ src p e), ("selection", sel)]
    else
      emit <| .obj #[("rec", .str "cmd"), ("cmd", .num i), ("kind", .str (toString k)),
        ("range", rangeJ src p e)]
  -- written tactics and the steps that ran them
  let kinds := match Parser.getCategory (Parser.parserExtension.getState s.commandState.env).categories `tactic with
    | some c => c.kinds
    | none => {}
  let mut wtacs : Array WTac := #[]
  for i in [0:cmds.size] do
    let ((_ : Nat), ws) := (collectW kinds i none #[] cmds[i]! 0).run wtacs
    wtacs := ws
  let wkey (c s e : Nat) (k : Name) : String := s!"{c}|{s}|{e}|{k}"
  let mut wIndex : Std.HashMap String Nat := {}
  for w in wtacs do
    wIndex := wIndex.insert (wkey w.cmd w.start.byteIdx w.stop.byteIdx w.stx.getKind) w.id
  let mut runOf : Array (Option Nat) := Array.replicate steps.size none
  let mut runs : Array (Array Nat) := Array.replicate wtacs.size #[]
  for st in steps do
    if let (some p, some e) := (st.pos?, st.tailPos?) then
      if let some wid := wIndex[wkey st.cmd p.byteIdx e.byteIdx st.ti.stx.getKind]? then
        if !ancestorRuns steps runOf wid st.parent then
          runOf := runOf.set! st.id (some wid)
          runs := runs.modify wid (·.push st.id)
  -- innermost written tactic containing a message's start
  let tacOwnerOf (m : Msg) : Option Nat := Id.run do
    let mut best : Option (Nat × Nat) := none  -- (width, id); later ids are deeper on ties
    for w in wtacs do
      if w.start ≤ m.start && m.start < w.stop || (w.start == w.stop && m.start == w.start) then
        let wd := w.stop.byteIdx - w.start.byteIdx
        match best with
        | none => best := some (wd, w.id)
        | some (bw, _) => if wd ≤ bw then best := some (wd, w.id)
    return best.map (·.2)
  let tacOwners := msgs.map tacOwnerOf
  -- steps
  let ref ← IO.mkRef ({} : GoalNumbers)
  let mut nCanonical := 0
  let mut nShown := 0
  for st in steps do
    let range := match st.pos?, st.tailPos? with
      | some p, some e => rangeJ src p e
      | _, _ => .null
    let trailEnd := match st.tailPos? with
      | some e => J.num (src.raw (e.byteIdx + st.ti.stx.getTrailingSize))
      | none => .null
    let synth := match st.ti.stx.getPos? (canonicalOnly := false), st.ti.stx.getTailPos? (canonicalOnly := false) with
      | some p, some e => if st.canonical then J.null else .arr #[.num (src.raw p.byteIdx), .num (src.raw e.byteIdx)]
      | _, _ => .null
    let gb ← goalsJ ref st.ctx st.ti.mctxBefore st.ti.goalsBefore
    let ga ← goalsJ ref st.ctx st.ti.mctxAfter st.ti.goalsAfter
    let own := (msgs.zip owners).filter (fun (m, o) => o == some st.id && m.severity == "error") |>.map (·.1.id)
    let inside := match st.pos?, st.tailPos? with
      | some p, some e => msgs.any fun m => m.severity == "error" && p ≤ m.start && m.start ≤ e
      | _, _ => false
    if st.canonical then nCanonical := nCanonical + 1
    let shown := !before[st.id]!.isEmpty || !after[st.id]!.isEmpty
    if shown then nShown := nShown + 1
    emit <| .obj #[("rec", .str "step"), ("id", .num st.id), ("cmd", .num st.cmd),
      ("decl", optStr (st.ctx.parentDecl?.map toString)),
      ("path", .arr (st.path.map J.num)), ("parent", optNat st.parent), ("depth", .num st.depth),
      ("tactic", optNat (runOf[st.id]?.join)),
      ("kind", .str (toString st.ti.stx.getKind)), ("elaborator", .str (toString st.ti.elaborator)),
      ("text", .str (stepText src st)), ("canonical", .bool st.canonical), ("range", range),
      ("trail_end", trailEnd), ("synthetic_byte", synth),
      ("n_before", .num st.ti.goalsBefore.length), ("n_after", .num st.ti.goalsAfter.length),
      ("goals_before", gb), ("goals_after", ga),
      ("error", .bool !own.isEmpty), ("error_msgs", .arr (own.map J.num)), ("error_inside", .bool inside),
      ("shown", .bool shown), ("cursor_before", toIntervals before[st.id]!),
      ("cursor_after", toIntervals after[st.id]!)]
  -- written tactics
  let mut nRan := 0
  for w in wtacs do
    let rs := runs[w.id]!
    if !rs.isEmpty then nRan := nRan + 1
    let own := (msgs.zip tacOwners).filter (fun (m, o) => o == some w.id && m.severity == "error")
      |>.map (·.1.id)
    let inside := msgs.any fun m => m.severity == "error" && w.start ≤ m.start && m.start ≤ w.stop
    emit <| .obj #[("rec", .str "tactic"), ("id", .num w.id), ("cmd", .num w.cmd),
      ("decl", cmdName[w.cmd]!), ("path", .arr (w.path.map J.num)), ("parent", optNat w.parent),
      ("depth", .num (w.path.size - 1)), ("kind", .str (toString w.stx.getKind)),
      ("text", .str (src.text w.start w.stop)), ("range", rangeJ src w.start w.stop),
      ("runs", .arr (rs.map J.num)), ("ran", .bool !rs.isEmpty),
      ("error", .bool !own.isEmpty), ("error_msgs", .arr (own.map J.num)),
      ("error_inside", .bool inside)]
  -- messages
  let mut nErr := 0
  let mut nWarn := 0
  let mut nInfo := 0
  for ((m, o), t) in (msgs.zip owners).zip tacOwners do
    match m.severity with
    | "error" => nErr := nErr + 1
    | "warning" => nWarn := nWarn + 1
    | _ => nInfo := nInfo + 1
    emit <| .obj #[("rec", .str "msg"), ("id", .num m.id), ("severity", .str m.severity),
      ("range", rangeJ src m.start m.stop), ("display_end", lspJ src m.displayStop),
      ("step", optNat o), ("tactic", optNat t), ("unsolved_goals", .bool m.unsolvedGoals),
      ("silent", .bool m.silent), ("text", .str m.text)]
  emit <| .obj #[("rec", .str "summary"), ("commands", .num cmds.size), ("decls", .num nDecls),
    ("steps", .num steps.size), ("canonical_steps", .num nCanonical), ("shown_steps", .num nShown),
    ("tactics", .num wtacs.size), ("tactics_ran", .num nRan),
    ("tactics_not_run", .num (wtacs.size - nRan)),
    ("errors", .num nErr), ("warnings", .num nWarn), ("infos", .num nInfo),
    ("holes", .num holes), ("multi_result_positions", .num multi),
    ("ambiguous_matches", .num ambiguous), ("unmatched_results", .num unmatched),
    ("trees", .num trees.size)]
  -- invariants of the recording itself: a violation makes the run fail (exit 3)
  let mut bad : Array String := #[]
  if holes > 0 then bad := bad.push s!"{holes} info-tree holes (unfinished snapshots)"
  if trees.size != cmds.size then bad := bad.push s!"{trees.size} info trees for {cmds.size} commands"
  if ambiguous > 0 then bad := bad.push s!"{ambiguous} goalsAt? results matched more than one step"
  if unmatched > 0 then bad := bad.push s!"{unmatched} goalsAt? results matched no step"
  for b in bad do
    IO.eprintln s!"infoview-oracle: invariant violated in {file}: {b}"
  if let some out := termsOut then
    let tacRanges := wtacs.map fun w => (w.start.byteIdx, w.stop.byteIdx)
    writeTerms out file src trees cmds cmdName modName tacRanges
  return if bad.isEmpty then 0 else 3

end InfoviewOracle

def main (args : List String) : IO UInt32 := do
  match args with
  | [file] => InfoviewOracle.run file
  | [file, termsOut] => InfoviewOracle.run file (some termsOut)
  | _ =>
    IO.eprintln "usage: lean --run Recorder.lean <file.lean> [<terms.jsonl>]"
    return 64
