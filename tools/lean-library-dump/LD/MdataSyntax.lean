/-
LD.MdataSyntax: the `ofSyntax` values of the `mdata` nodes of a dumped library, as structural JSON
(wave E1, step S2; design `e1-kernel-design.DECISION.md` K1.g, the independent source of gate
G-MDATA-SYNTAX).

  librarydump mdata-syntax --root R [--base DIR]… --out FILE

The environment of the dump's private level (`LD.Run`): `importModules #[B…, R]` (the bases' roots,
read from each base dump directory's `root-module.txt`, then R) at `OLeanLevel.private`; the bases'
modules (their `modules.txt`) must be the exact prefix of the environment's module list (else exit
7, as the dump). The constants are the dump's declaration list (`LD.constantList` with the bases'
module count: every not excluded constant whose first module is an own module, `env.find?`'s copy)
and, for every name with rows in several own modules, each module's own copy
(`ModuleData.constants`, the dump's `constant_copy` table). Their expressions, as the dump writes
them: the type; the value of a definition, theorem or opaque; the right-hand sides of a recursor's
rules. Every `mdata` node of these expressions (each distinct subterm visited once) contributes its
entries whose value is `DataValue.ofSyntax`.

Output: one JSON line per DISTINCT value, sorted by the key (UTF-8 byte order), `{"repr": R,
"syntax": S}` (`Json.compress` writes every object's keys sorted, so the key order on a line is
the sorted one, not the order shown here). `R` is
`reprStr` of the `DataValue`, the exact text an `mdata` record of the dump holds for it
(`LD.kvMapJson`, RECORDS.md section 2.2), so a reader looks a record's value up by its text. `S` is
the `Syntax` tree with what a record can carry (RECORDS.md section 12):

* `{"missing":{}}`
* `{"node":{"info":I,"kind":N,"args":[S…]}}`
* `{"atom":{"info":I,"val":"…"}}`
* `{"ident":{"info":I,"rawVal":"…","val":N,"preresolved":[P…]}}`, `rawVal` = the substring's
  content (`Repr Substring.Raw` prints only that, Init/Data/Repr.lean:410-411)
* `I` = `{"original":{"leading":"…","pos":n,"trailing":"…","endPos":n}}` (leading and trailing:
  contents; positions: `byteIdx`), `{"synthetic":{"pos":n,"endPos":n,"canonical":b}}`, `{"none":{}}`
* `P` = `{"namespace":N}`, `{"decl":{"name":N,"fields":["…"…]}}`
* `N` = the name as a JSON array of its components (strings, numbers), anonymous `[]`.

Prints one `MDATA_SYNTAX` summary line (distinct values, `mdata` nodes and entries visited,
constants). One environment per process.
-/
import LD.Run
open Lean

namespace LD.MdataSyntax

def nameJson (n : Name) : Json :=
  Json.arr (n.components.toArray.map fun c => match c with
    | .num _ i => toJson i
    | .str _ s => Json.str s
    | .anonymous => Json.null)

def subJson (s : Substring.Raw) : Json :=
  Json.str (Substring.Raw.Internal.toString s)

def infoJson : SourceInfo → Json
  | .original leading pos trailing endPos =>
    Json.mkObj [("original", Json.mkObj [("leading", subJson leading), ("pos", toJson pos.byteIdx),
      ("trailing", subJson trailing), ("endPos", toJson endPos.byteIdx)])]
  | .synthetic pos endPos canonical =>
    Json.mkObj [("synthetic", Json.mkObj [("pos", toJson pos.byteIdx), ("endPos", toJson endPos.byteIdx),
      ("canonical", toJson canonical)])]
  | .none => Json.mkObj [("none", Json.mkObj [])]

def preJson : Syntax.Preresolved → Json
  | .namespace ns => Json.mkObj [("namespace", nameJson ns)]
  | .decl n fields => Json.mkObj [("decl", Json.mkObj [("name", nameJson n),
      ("fields", Json.arr (fields.toArray.map Json.str))])]

partial def syntaxJson : Syntax → Json
  | .missing => Json.mkObj [("missing", Json.mkObj [])]
  | .node info kind args => Json.mkObj [("node", Json.mkObj [("info", infoJson info),
      ("kind", nameJson kind), ("args", Json.arr (args.map syntaxJson))])]
  | .atom info val => Json.mkObj [("atom", Json.mkObj [("info", infoJson info), ("val", Json.str val)])]
  | .ident info rawVal val pre => Json.mkObj [("ident", Json.mkObj [("info", infoJson info),
      ("rawVal", subJson rawVal), ("val", nameJson val), ("preresolved", Json.arr (pre.toArray.map preJson))])]

structure St where
  visited : Std.HashSet Expr := {}
  values : Std.HashMap String Json := {}
  mdataNodes : Nat := 0
  entries : Nat := 0

/-- Every `mdata` node of `e` (each distinct subterm once, `Expr`'s `BEq`/`Hashable`). -/
partial def visit (e : Expr) : StateM St Unit := do
  if (← get).visited.contains e then return
  modify fun s => { s with visited := s.visited.insert e }
  match e with
  | .mdata d b =>
    modify fun s => { s with mdataNodes := s.mdataNodes + 1 }
    for (_, v) in d.entries do
      modify fun s => { s with entries := s.entries + 1 }
      if let .ofSyntax stx := v then
        let key := reprStr v
        unless (← get).values.contains key do
          modify fun s => { s with values := s.values.insert key (syntaxJson stx) }
    visit b
  | .app f a => visit f; visit a
  | .lam _ t b _ | .forallE _ t b _ => visit t; visit b
  | .letE _ t v b _ => visit t; visit v; visit b
  | .proj _ _ x => visit x
  | _ => pure ()

/-- The expressions the dump writes for a constant. -/
def exprsOf (ci : ConstantInfo) : Array Expr :=
  match ci with
  | .defnInfo v => #[v.type, v.value]
  | .thmInfo v => #[v.type, v.value]
  | .opaqueInfo v => #[v.type, v.value]
  | .recInfo v => #[v.type] ++ v.rules.toArray.map (·.rhs)
  | ci => #[ci.type]

def run (root : Name) (bases : Array System.FilePath) (out : System.FilePath) : IO UInt32 := do
  let t0 ← IO.monoNanosNow
  let mut baseRoots : Array Name := #[]
  let mut baseModules : Array Name := #[]
  for b in bases do
    let rl := (← IO.FS.lines (b / "root-module.txt")).filter (!·.isEmpty)
    unless rl.size == 1 do
      throw (IO.userError s!"{b / "root-module.txt"}: {rl.size} roots; this version reads exactly one")
    baseRoots := baseRoots.push (nameOfKey rl[0]!)
    baseModules := baseModules ++ ((← IO.FS.lines (b / "modules.txt")).filter (!·.isEmpty)).map nameOfKey
  let nBase := baseModules.size
  let env ← importModules ((baseRoots.push root).map fun r => ({ module := r } : Import)) {}
    (level := .private)
  let envMods := env.header.moduleNames
  for h : j in [0:baseModules.size] do
    if envMods[j]? != some baseModules[j] then
      IO.eprintln s!"PREFIX\tindex={j}\texpected={baseModules[j]}\tenvironment={(envMods[j]?).getD .anonymous}\tbase_modules={nBase}"
      return 7
  let (list, rows) := constantList env nBase
  let mut nRows : Std.HashMap Name Nat := {}
  for (i, _, n, _, _, _) in rows do
    if i ≥ nBase then nRows := nRows.insert n (nRows.getD n 0 + 1)
  let mut exprs : Array Expr := #[]
  for c in list do
    if let some ci := env.find? c then exprs := exprs ++ exprsOf ci
  let mut copies := 0
  for (i, k, n, _, _, ex) in rows do
    if i < nBase || nRows.getD n 0 < 2 || ex.isSome then continue
    if let some ci := env.header.moduleData[i]!.constants[k]? then
      exprs := exprs ++ exprsOf ci
      copies := copies + 1
  let ((), st) := (exprs.forM visit).run {}
  let lines := (st.values.toArray.qsort (fun a b => a.1 < b.1)).map fun (k, j) =>
    (Json.mkObj [("repr", Json.str k), ("syntax", j)]).compress
  writeLines out lines
  let t1 ← IO.monoNanosNow
  IO.println s!"MDATA_SYNTAX\troot={root}\tbase_modules={nBase}\tmodules={envMods.size}\tconstants={list.size}\tcopies={copies}\tmdata_nodes={st.mdataNodes}\tentries={st.entries}\tvalues={lines.size}\tseconds={(t1 - t0).toFloat / 1e9}"
  return 0

end LD.MdataSyntax
