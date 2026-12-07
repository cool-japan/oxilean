/-
LD.Hash: hash vectors computed by Lean itself (plan `PLAN-elab-core.md` D7 `--hash-vectors`; wave
E0 part 1c, gate G-2). OxiLean needs Lean's hash values bit for bit wherever they decide names
(quotation contexts, `withInitQuotContext`), iteration orders or numbering; these vectors are the
reference its ports are tested against.

  librarydump hash-vectors --out FILE [--texts FILE] [--name-arrays FILE]

One environment, `import Init` and `import Std` (Init and Std, at the private level of a non-module file). `--texts`:
one JSON string per line (the command texts of the fixtures); `--name-arrays`: one JSON array of
`nameKey` texts per line (the `declId` arrays of the fixtures' declarations). Output: a TSV with one
row per vector, `kind <TAB> input <TAB> value`, sorted by the row text (UTF-8 byte order, `String`
`<`), duplicates removed. `input` is JSON text (strings JSON-escaped by `Json.compress`, so a row
never holds a raw tab or newline); `value` is decimal. Kinds and the Lean function each one calls:

* `string`      `String.hash` (`lean_string_hash`: MurmurHash64A, seed 11)
* `name`        `Name.hash` (`Init/Prelude.lean:4910`); input = `nameKey`
* `mix64`       `mixHash a b` (`lean_uint64_mix_hash`); input = `[a,b]`
* `mix32`       `mixHash32 a b` (`lean_uint32_mix_hash`); input = `[a,b]`
* `nat`         `hash (n : Nat)` (`UInt64.ofNat`, `Init/Data/Hashable.lean:15`)
* `int`         `hash (i : Int)` (`Init/Data/Hashable.lean:64`); input = decimal text
* `bool`, `option_nat`, `prod_nat`, `list_nat`, `array_nat`: the `Hashable` instances of
  `Init/Data/Hashable.lean`
* `literal_nat` `Literal.hash (.natVal n)` (`Lean/Expr.lean:34`)
* `level`       `Level.hash` of generated levels (`Lean/Level.lean:112`); input = `toString`
* `array_name`  `hash (ns : Array Name)` (the hint of `MutualDef.lean:1575`); input = JSON array
* `expr_type`, `expr_value`: `Expr.hash` of the type / value of every constant of Init and Std
  (`Lean/Expr.lean:482-522`); input = the constant's `nameKey`

A summary line goes to stdout: the counts per kind, the number of distinct Init and Std constants
(the union of the modules' `constNames`, each found by `env.find?` in an Init or Std module), and
whether every one of them has a `name` row. The independent count is the gate's: `init-constants.tsv`
of part 1b for Init (`gates/check_hash.py`).
-/
import LD.Run
open Lean

namespace LD.Hash

/-- A 64-bit linear congruential generator (Knuth's MMIX constants), seed fixed, so that a second
run gives the same vectors. -/
def lcg (x : UInt64) : UInt64 := x * 6364136223846793005 + 1442695040888963407

def row (kind : String) (input : Json) (v : UInt64) : String :=
  s!"{kind}\t{input.compress}\t{v.toNat}"

def row32 (kind : String) (input : Json) (v : UInt32) : String :=
  s!"{kind}\t{input.compress}\t{v.toNat}"

/-- Generated strings: every length 0..40 (each tail length of the 8-byte blocks), non-ASCII text
of 2-, 3- and 4-byte UTF-8 characters, control characters, and 500 pseudo-random strings over a
mixed alphabet. -/
def extraStrings : Array String := Id.run do
  let mut out : Array String := #[]
  let base := "abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGHIJ"
  for n in [0:41] do
    out := out.push (String.ofList (base.toList.take n))
  out := out ++ #["α", "αβγ", "∀ x, x = x", "⟨a, b⟩", "𝓝", "𝔽₂", "x₁ x₂", "→←↔", "日本語のテキスト",
    "\t", "\n", "\r\n", "a\u0000b", "\"quoted\"", "back\\slash", " ", "  leading", "trailing  ",
    "_hygCtx", "_hyg", "_@", "s01_term_fun"]
  let alphabet : Array Char := #['a', 'Z', '0', '_', '.', ' ', 'α', '∀', '𝓝', '\n', '₁', '⟩']
  let mut x : UInt64 := 42
  for _ in [0:500] do
    x := lcg x
    let len := (x >>> 33).toNat % 70
    let mut s := ""
    for _ in [0:len] do
      x := lcg x
      s := s.push (alphabet[(x >>> 33).toNat % alphabet.size]!)
    out := out.push s
  return out

def natInputs : Array Nat := Id.run do
  let mut out : Array Nat := #[0, 1, 2, 3, 7, 11, 13, 17, 255, 256, 65535, 65536, 2^31, 2^32 - 1, 2^32,
    2^63 - 1, 2^63, 2^64 - 1, 2^64, 2^64 + 1, 2^64 + 17, 2^65, 2^100 + 12345, 2^128 + 3]
  let mut x : UInt64 := 7
  for _ in [0:200] do
    x := lcg x
    out := out.push x.toNat
    out := out.push (x.toNat * 2^64 + 5)
  return out

def levels : Array Level := Id.run do
  let u := Level.param `u
  let v := Level.param `v
  let mut out : Array Level := #[]
  let mut l := Level.zero
  for _ in [0:12] do
    out := out.push l
    out := out.push (Level.max l u)
    out := out.push (Level.imax u l)
    out := out.push (Level.max v (Level.succ l))
    l := Level.succ l
  out := out ++ #[u, v, Level.succ u, Level.max u v, Level.imax u v, Level.imax (Level.succ u) (Level.max u v)]
  return out

def readLines (p? : Option System.FilePath) : IO (Array String) := do
  let some p := p? | return #[]
  return (← IO.FS.lines p).filter (· ≠ "")

def run (out : System.FilePath) (texts? arrays? : Option System.FilePath) : IO UInt32 := do
  let t0 ← IO.monoNanosNow
  unsafe enableInitializersExecution
  -- `Init` explicitly as well: `import Std` alone does not reach every Init module (for example
  -- `Init.WFComputable`, found by gate G-2)
  let env ← importModules #[{ module := `Init }, { module := `Std }] {} (loadExts := true)
  let modNames := env.header.moduleNames
  let isLib (m : Name) : Bool := m.getRoot == `Init || m.getRoot == `Std
  -- the library's constants: every name of an Init or Std module's `constNames` (imported
  -- constants are stored lazily per module, so there is no other enumeration); each is checked
  -- against `env.find?` and `env.getModuleIdxFor?` (the module the environment assigns it to)
  let mut libConsts : Array (Name × ConstantInfo) := #[]
  let mut route2 : NameHashSet := {}
  let mut initNames : NameHashSet := {}
  let mut stdNames : NameHashSet := {}
  let mut inconsistent : Array String := #[]
  for h : i in [0:modNames.size] do
    let m := modNames[i]
    if !isLib m then continue
    for n in env.header.moduleData[i]!.constNames do
      if route2.contains n then continue
      route2 := route2.insert n
      if m.getRoot == `Init then initNames := initNames.insert n else stdNames := stdNames.insert n
      match env.find? n, env.getModuleIdxFor? n with
      | some ci, some j =>
        libConsts := libConsts.push (n, ci)
        unless isLib modNames[j.toNat]! do inconsistent := inconsistent.push (nameKey n)
      | _, _ => inconsistent := inconsistent.push (nameKey n)
  let mut rows : Array String := #[]
  -- names, their string components, and generated numeric names
  let mut strs : Std.HashSet String := {}
  let mut nameSet : NameHashSet := {}
  for (n, _) in libConsts do nameSet := nameSet.insert n
  for big in [0, 1, 17, 2^32, 2^64 - 1, 2^64, 2^64 + 5, 2^80] do
    nameSet := nameSet.insert (Name.mkNum `x big)
    nameSet := nameSet.insert (Name.mkStr (Name.mkNum `_private.Init.Core big) "y")
  for n in nameSet.toArray do
    rows := rows.push (row "name" (Json.str (nameKey n)) n.hash)
    for c in n.components do
      if let .str _ s := c then strs := strs.insert s
  for s in extraStrings do strs := strs.insert s
  for l in ← readLines texts? do
    match Json.parse l with
    | .ok (.str s) => strs := strs.insert s
    | _ => throw (IO.userError s!"--texts: not a JSON string: {l}")
  for s in strs.toArray do rows := rows.push (row "string" (Json.str s) s.hash)
  -- mixing functions
  let mut x : UInt64 := 1
  let edge : Array UInt64 := #[0, 1, 7, 11, 13, 1723, 0xffffffffffffffff, 0xc6a4a7935bd1e995]
  for a in edge do
    for b in edge do
      rows := rows.push (row "mix64" (toJson #[a.toNat, b.toNat]) (mixHash a b))
      rows := rows.push (row32 "mix32" (toJson #[a.toUInt32.toNat, b.toUInt32.toNat]) (mixHash32 a.toUInt32 b.toUInt32))
  for _ in [0:2000] do
    x := lcg x
    let a := x
    x := lcg x
    let b := x
    rows := rows.push (row "mix64" (toJson #[a.toNat, b.toNat]) (mixHash a b))
    rows := rows.push (row32 "mix32" (toJson #[(a >>> 32).toUInt32.toNat, (b >>> 32).toUInt32.toNat])
      (mixHash32 (a >>> 32).toUInt32 (b >>> 32).toUInt32))
  -- small instances
  for n in natInputs do
    rows := rows.push (row "nat" (Json.str (toString n)) (hash n))
    rows := rows.push (row "literal_nat" (Json.str (toString n)) (Literal.natVal n).hash)
    rows := rows.push (row "int" (Json.str (toString (Int.ofNat n))) (hash (Int.ofNat n)))
    rows := rows.push (row "int" (Json.str (toString (Int.negSucc n))) (hash (Int.negSucc n)))
    rows := rows.push (row "option_nat" (Json.str (toString n)) (hash (some n)))
    rows := rows.push (row "prod_nat" (toJson #[toString n, toString (n + 1)]) (hash (n, n + 1)))
  rows := rows.push (row "option_nat" Json.null (hash (none : Option Nat)))
  rows := rows.push (row "bool" (toJson true) (hash true))
  rows := rows.push (row "bool" (toJson false) (hash false))
  for k in [0:20] do
    let xs := (List.range k).map (· * 3 + 1)
    rows := rows.push (row "list_nat" (toJson xs) (hash xs))
    rows := rows.push (row "array_nat" (toJson xs.toArray) (hash xs.toArray))
  for l in levels do rows := rows.push (row "level" (Json.str (toString l)) l.hash)
  -- name arrays: the fixtures' declId arrays and the `all` arrays of the library
  let mut arrays : Std.HashSet (Array Name) := {}
  for l in ← readLines arrays? do
    match Json.parse l with
    | .ok (.arr ks) => arrays := arrays.insert (ks.map fun k => nameOfKey (match k with | .str s => s | j => j.compress))
    | _ => throw (IO.userError s!"--name-arrays: not a JSON array: {l}")
  for (_, ci) in libConsts do
    match ci with
    | .defnInfo v => arrays := arrays.insert v.all.toArray
    | .thmInfo v => arrays := arrays.insert v.all.toArray
    | .opaqueInfo v => arrays := arrays.insert v.all.toArray
    | .inductInfo v => arrays := arrays.insert v.all.toArray
    | _ => pure ()
  arrays := arrays.insert #[]
  for a in arrays.toArray do
    rows := rows.push (row "array_name" (Json.arr (a.map fun n => Json.str (nameKey n))) (hash a))
  -- expressions
  for (n, ci) in libConsts do
    rows := rows.push (row "expr_type" (Json.str (nameKey n)) ci.type.hash)
    if let some v := ci.value? (allowOpaque := true) then
      rows := rows.push (row "expr_value" (Json.str (nameKey n)) v.hash)
  -- sort, deduplicate, write
  let sorted := rows.qsort (· < ·)
  let mut uniq : Array String := #[]
  for r in sorted do
    if uniq.back? != some r then uniq := uniq.push r
  writeLines out uniq
  let mut counts : Std.HashMap String Nat := {}
  for r in uniq do
    let k := (r.splitOn "\t").headD ""
    counts := counts.insert k (counts.getD k 0 + 1)
  let allCovered := libConsts.all fun (n, _) => nameSet.contains n
  let t1 ← IO.monoNanosNow
  let countsJ := Json.mkObj ((counts.toList.toArray.qsort (fun a b => a.1 < b.1)).toList.map fun (k, v) => (k, toJson v))
  IO.println s!"HASH\trows={uniq.size}\tcounts={countsJ.compress}\tlib_constants={libConsts.size}\tinit_modules={(modNames.filter (·.getRoot == `Init)).size}\tstd_modules={(modNames.filter (·.getRoot == `Std)).size}\tinit_names={initNames.size}\tstd_names={stdNames.size}\tinconsistent={inconsistent.size}\tall_names_covered={allCovered}\tseconds={(t1 - t0).toFloat / 1e9}"
  return 0

end LD.Hash
