/-
GD.Summaries: the three summary tables of a dump root, computed from its records (no Lean
environment is imported).

* `primitives.tsv`: one row per line of `primitives.txt` (name, module, arity, reason) with the
  number of `prim` nodes naming it in the parser trees, `def` bodies and alias values of `core`,
  of `mathlib` and of all per-file dumps (`local/**`).
* `opaque.tsv`: one row per `def` record of form `opaque` (first occurrence in the order core,
  mathlib, per-file dumps sorted by path; a per-file `def` of a name that has a record in core or
  mathlib is skipped: per-file mode imports without private bodies, so an imported definition can
  look like "no definition" there), with the parser records and definitions that reach it through
  `refs`.
* `categories.tsv`: one row per `category` record of core and mathlib, with the counts of the
  parser records of that environment filed under it (leading/trailing, global/scoped).

The column lists are `PRIMITIVES_COLUMNS`, `OPAQUE_COLUMNS` and `CATEGORIES_COLUMNS` of the Rust
module `oxilean_syntax::grammar`.
-/
import Lean.Data.Json
import Std.Data.HashMap
import Std.Data.HashSet
open Lean

namespace GD.Summaries

/-- A field of an object (`null` when absent). -/
def field (j : Json) (k : String) : Json := (j.getObjVal? k).toOption.getD .null

/-- A name as text: a string as is, an array of components joined with `.`. -/
def nameText : Json → String
  | .str s => s
  | .arr cs => ".".intercalate (cs.toList.map fun
      | .str s => s
      | .num n => toString n
      | other => other.compress)
  | .null => ""
  | other => other.compress

/-- A value as a table cell: strings raw, absent/null empty, everything else as JSON. -/
def cell : Json → String
  | .null => ""
  | .str s => s
  | .bool b => toString b
  | .num n => toString n
  | other => other.compress

/-- Whitespace runs collapsed to one space, ends trimmed. -/
def oneLine (s : String) : String := Id.run do
  let mut out := ""
  let mut gap := false
  for c in s.toList do
    if c.isWhitespace then
      gap := true
    else
      if gap && !out.isEmpty then out := out.push ' '
      gap := false
      out := out.push c
  return out

/-- The records of a `.jsonl` file. -/
def records (path : System.FilePath) : IO (Array Json) := do
  let mut out := #[]
  for line in ← IO.FS.lines path do
    if line.trimAscii.isEmpty then continue
    match Json.parse line with
    | .ok j => out := out.push j
    | .error e => throw <| IO.userError s!"{path}: {e}"
  return out

/-- Every `.jsonl` file below `dir`, sorted by path. -/
partial def jsonlBelow (dir : System.FilePath) : IO (Array System.FilePath) := do
  unless ← dir.isDir do return #[]
  let mut out := #[]
  for e in ← dir.readDir do
    if ← e.path.isDir then
      out := out ++ (← jsonlBelow e.path)
    else if e.path.extension == some "jsonl" then
      out := out.push e.path
  return out.qsort (fun a b => a.toString < b.toString)

/-- Counts the `prim` nodes of a tree. -/
partial def countPrims (j : Json) (acc : Std.HashMap String Nat) : Std.HashMap String Nat :=
  match j with
  | .obj kvs =>
    let acc := if field j "t" == .str "prim" then
        let n := nameText (field j "name")
        acc.insert n (acc.getD n 0 + 1)
      else acc
    kvs.foldl (fun acc _ v => countPrims v acc) acc
  | .arr xs => xs.foldl (fun acc v => countPrims v acc) acc
  | _ => acc

/-- The trees of a record whose `prim` nodes count as uses. -/
def treesOf (j : Json) : Array Json :=
  match cell (field j "type") with
  | "parser" => #[field j "tree"]
  | "def" => #[field j "tree", field j "body"]
  | "alias" => #[field j "value"]
  | _ => #[]

def primUses (rs : Array Json) (acc : Std.HashMap String Nat) : Std.HashMap String Nat :=
  rs.foldl (fun acc r => (treesOf r).foldl (fun acc t => countPrims t acc) acc) acc

def refsOf (j : Json) : Array String :=
  match field j "refs" with
  | .arr xs => xs.map nameText
  | _ => #[]

def sortStrings (xs : Array String) : Array String := xs.qsort (· < ·)

/-- Writes the three tables into `root`. `prims` is `primitives.txt`. Returns 1 when a `prim`
node names a constant that `primitives.txt` does not list. -/
def writeSummaries (root : System.FilePath) (prims : System.FilePath) : IO UInt32 := do
  let envs : Array (String × System.FilePath) :=
    #[("core", root / "core.jsonl"), ("mathlib", root / "mathlib.jsonl")]
  let mut envRecords : Array (String × Array Json) := #[]
  for (e, p) in envs do
    let aliases := root / s!"{e}.aliases.jsonl"
    let mut rs ← records p
    if ← aliases.pathExists then
      rs := rs ++ (← records aliases)
    envRecords := envRecords.push (e, rs)
  let localDir := root / "local"
  let localFiles ← jsonlBelow localDir
  let mut localRecords : Array (String × Array Json) := #[]
  for p in localFiles do
    let rel := (p.toString.drop (localDir.toString.length + 1)).toString
    localRecords := localRecords.push (s!"local:{rel}", ← records p)
  -- primitives.tsv
  let uses : Array (Std.HashMap String Nat) :=
    envRecords.map (fun (_, rs) => primUses rs {}) |>.push
      (localRecords.foldl (fun acc (_, rs) => primUses rs acc) {})
  let mut rows : Array (Array String) := #[]
  for line in ← IO.FS.lines prims do
    if line.startsWith "#" || line.trimAscii.isEmpty then continue
    let cs := (line.splitOn "\t").toArray
    rows := rows.push #[cs[0]?.getD "", cs[1]?.getD "", cs[2]?.getD "", cs[3]?.getD ""]
  let listed : Std.HashSet String := rows.foldl (fun s r => s.insert r[0]!) {}
  let unknown := sortStrings <| uses.foldl (fun acc u =>
    u.fold (fun acc n _ => if listed.contains n || acc.contains n then acc else acc.push n) acc) #[]
  let useOf (i : Nat) (n : String) : Nat := (uses[i]?.getD {}).getD n 0
  let primRows := rows.qsort (fun a b =>
    let (ua, ub) := (useOf 0 a[0]!, useOf 0 b[0]!)
    ua > ub || (ua == ub && a[0]! < b[0]!))
  let mut out := "primitive\tmodule\tarity\twhy_primitive\tuses_core\tuses_mathlib\tuses_local\n"
  for r in primRows do
    let n := r[0]!
    out := out ++ "\t".intercalate [n, r[1]!, r[2]!, r[3]!, toString (useOf 0 n),
      toString (useOf 1 n), toString (useOf 2 n)] ++ "\n"
  IO.FS.writeFile (root / "primitives.tsv") out
  -- opaque.tsv
  let mut envKnown : Std.HashSet String := {}
  for (_, rs) in envRecords do
    for j in rs do
      let n := nameText (if field j "decl" != .null then field j "decl" else field j "name")
      envKnown := envKnown.insert n
  let mut opaqueRows : Array (String × String × Json) := #[]
  let mut opaqueSeen : Std.HashSet String := {}
  let mut graph : Std.HashMap String (Array String) := {}
  let mut parsers : Std.HashSet String := {}
  for (e, rs) in envRecords ++ localRecords do
    let isEnv := envs.any (·.1 == e)
    for j in rs do
      let ty := cell (field j "type")
      if ty == "parser" then
        let d := nameText (field j "decl")
        parsers := parsers.insert d
        graph := graph.insert d ((graph.getD d #[]) ++ refsOf j)
      else if ty == "def" then
        let n := nameText (field j "name")
        if !isEnv && envKnown.contains n then continue
        graph := graph.insert n ((graph.getD n #[]) ++ refsOf j)
        if cell (field j "form") == "opaque" && !opaqueSeen.contains n then
          opaqueSeen := opaqueSeen.insert n
          opaqueRows := opaqueRows.push (n, e, j)
  let mut rev : Std.HashMap String (Std.HashSet String) := {}
  for (a, bs) in graph.toList do
    for b in bs do
      rev := rev.insert b ((rev.getD b {}).insert a)
  let opaqueSorted := opaqueRows.qsort (fun a b => a.1 < b.1)
  let mut outOpaque := "name\tmodule\tlocation\tfirst_env\treason\ttype\tdirect_referrers\treached_from_parsers_count\treached_from_parsers\n"
  for (n, e, j) in opaqueSorted do
    let mut seen : Std.HashSet String := {}
    let mut todo := #[n]
    while !todo.isEmpty do
      let x := todo.back!
      todo := todo.pop
      for y in (rev.getD x {}).toList do
        unless seen.contains y do
          seen := seen.insert y
          todo := todo.push y
    let ps := sortStrings (seen.toArray.filter parsers.contains)
    let shown := ",".intercalate (ps.toList.take 60) ++ (if ps.size > 60 then ",…" else "")
    let loc := match field j "line" with
      | .null => cell (field j "file")
      | l => s!"{cell (field j "file")}:{cell l}"
    let direct := ",".intercalate (sortStrings (rev.getD n {}).toArray).toList
    outOpaque := outOpaque ++ "\t".intercalate [n, nameText (field j "module"), loc, e, cell (field j "reason"),
      oneLine (cell (field j "type_pp")), direct, toString ps.size, shown] ++ "\n"
  IO.FS.writeFile (root / "opaque.tsv") outOpaque
  -- categories.tsv
  let mut outCats := "env\tname\tleading_ident_behavior\torigin\tdecl\tmodule\tscope\tactive\tnew_here\tkinds\tleading_table_entries\tleading_any\ttrailing_table_entries\ttrailing_any\tdumped_leading\tdumped_trailing\tdumped_global\tdumped_scoped\n"
  let mut categories := 0
  for (e, rs) in envRecords do
    let mut counts : Std.HashMap (String × String) Nat := {}
    for j in rs do
      if cell (field j "type") != "parser" then continue
      let c := nameText (field j "cat")
      let lead := if field j "leading" == .bool false then "trail" else "lead"
      let scope := cell (field j "scope")
      counts := counts.insert (c, lead) (counts.getD (c, lead) 0 + 1)
      counts := counts.insert (c, scope) (counts.getD (c, scope) 0 + 1)
    for j in rs do
      if cell (field j "type") != "category" then continue
      categories := categories + 1
      let c := nameText (field j "name")
      let active := match field j "active" with
        | .null => "true"
        | v => cell v
      outCats := outCats ++ "\t".intercalate ([e, c, cell (field j "behavior"), cell (field j "origin"),
        nameText (field j "decl"), nameText (field j "module"), cell (field j "scope"), active] ++
        (["new_here", "kinds", "leading_table_entries", "leading_any", "trailing_table_entries",
          "trailing_any"].map (fun k => cell (field j k))) ++
        (["lead", "trail", "global", "scoped"].map (fun k => toString (counts.getD (c, k) 0)))) ++ "\n"
  IO.FS.writeFile (root / "categories.tsv") outCats
  IO.println s!"SUMMARIES\tprimitives {primRows.size}\topaque {opaqueSorted.size}\tcategories {categories}\tlocal files {localFiles.size}"
  for n in unknown do
    IO.println s!"UNLISTED_PRIMITIVE\t{n}"
  return if unknown.isEmpty then 0 else 1

end GD.Summaries
