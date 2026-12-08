/-
GD.Signatures: the binders of every parser-typed function constant (W9, task 4.5).

The evaluator of parser-typed definitions (`oxilean_syntax::command`, task 4.5) builds, from the
source of a definition, the same walked expression this tool writes for it (`GD.Walk`). A call in
the source names only some arguments: Lean's elaborator fills in the others (`optParam` defaults,
`autoParam` tactics), coerces arguments to the parameter's type (a string literal where a `Parser`
is expected becomes `symbol "…"`), and drops nothing but the arguments the walk drops (proofs).
What the evaluator needs of a called constant is therefore its signature, which no other record
holds (`def` records keep the parameter types without `optParam`, primitives have no record):

`grammardump signatures --import M1,M2 --out FILE.jsonl --prims primitives.txt [--exclude-modules L]`
writes one JSON line per constant whose type is, after all leading binders (no reduction),
`Lean.Parser.Parser` or `Lean.Parser.TrailingParser` (the class `prim` / `comb` / `opaque` of
`GD.Walk.classify`, as in `grammardump ptyped`), modules in `env.header.moduleNames` order, then by
name:

  {"type":"signature","name":N,"module":M,"class":"prim"|"comb"|"opaque","result":R,
   "params":[{"i":0,"name":X,"binder":"default"|"implicit"|"strictImplicit"|"instImplicit",
              "parser":B,"proof":B,"type":T,"default":TREE?,"auto":TEXT?}, …]}

* `parser`: the parameter's type produces a parser (`resultIsParserReducible`, the test the walk
  uses to walk an argument as a parser); `proof`: its type is a proposition (the walk omits such
  arguments);
* `type`: the type as printed, without `optParam` / `autoParam` (as in `def` records);
* `default`: for an `optParam T v`, the value `v` walked exactly as the walk walks an argument of
  type `T` (`GD.Walk.walkArg`), the earlier parameters as `param` leaves; `default_text` instead
  when the value is outside the vocabulary of the walk (one default of the toolchain:
  `Lake.Toml.chAtom`'s `expected`, `toString` of a `Char`), as Lean prints it; `auto`: for an
  `autoParam T stx`, the tactic as Lean prints its syntax (`toString`).

It also writes, after the signatures, one line per **scalar constant**: a definition without
universe parameters whose type is (after `whnfR`) `Nat`, `String`, `Name` or `Bool` and whose
value `closedScalar` evaluates (each under a budget of 20000 heartbeats; a constant over budget
or not reducible is left out and counted):

  {"type":"value","name":N,"module":M,"value":LEAF}

`LEAF` is the leaf the walk writes for the constant used as an argument (`nat`/`str`/`name`/
`bool` with `sym` = the constant: `leading_parser:leadPrec` gives `nat 1022 sym
Lean.Parser.leadPrec`). The evaluator of task 4.5 reads them for identifiers in data positions.
-/
import GD.PTyped
open Lean Meta

namespace GD

def binderName : BinderInfo → String
  | .default => "default"
  | .implicit => "implicit"
  | .strictImplicit => "strictImplicit"
  | .instImplicit => "instImplicit"

unsafe def autoTacticTextUnsafe (stx : Expr) : MetaM String := do
  try
    let s ← Meta.evalExpr Syntax (mkConst ``Syntax) stx
    return toString s
  catch _ => return toString stx

@[implemented_by autoTacticTextUnsafe]
opaque autoTacticText (stx : Expr) : MetaM String

/-- The parameters of `c` with defaults and tactics, walked with `GD.Walk`'s vocabulary. -/
def signatureParams (c : Name) : WalkM (Array Json) := do
  let ci ← getConstInfo c
  forallTelescope ci.type fun xs _ => do
    let mut out : Array Json := #[]
    for h : i in [0:xs.size] do
      let x := xs[i]
      let d ← x.fvarId!.getDecl
      let raw := d.type
      let ty := raw.cleanupAnnotations
      let isP ← resultIsParserReducible ty
      let isPf ← (try isProp ty catch _ => pure false)
      let earlier := xs.extract 0 i
      let mut fields : List (String × Json) := [("i", toJson i), ("name", jname d.userName),
        ("binder", jstr (binderName d.binderInfo)), ("parser", toJson isP), ("proof", toJson isPf),
        ("type", jstr (← ppE ty))]
      if let some v := raw.getOptParamDefault? then
        let before := (← get).fallbacks
        let j ← withVars earlier (fun k n => Json.mkObj [("t", jstr "param"), ("i", toJson k), ("name", jname n)])
          (walkArg v ty 600)
        if (← get).fallbacks == before then
          fields := fields ++ [("default", j)]
        else
          -- outside the vocabulary of the walk: the text only (an evaluator that needs this
          -- default reports it); not a failure of the dump
          modify fun st => { st with fallbacks := before }
          fields := fields ++ [("default_text", jstr (← ppE v))]
      if let some tac := raw.getAutoParamTactic? then
        fields := fields ++ [("auto", jstr (← autoTacticText tac))]
      out := out.push (Json.mkObj fields)
    return out

/-- The class (`GD.Walk.classify`) and the parameters of `c`. -/
def signatureOf (c : Name) : WalkM (String × Array Json) := do
  let k ← classify c
  let ps ← signatureParams c
  let cls := match k with
    | .prim => "prim"
    | .comb => "comb"
    | .opaque _ => "opaque"
  return (cls, ps)

def dumpSignatures (imports : Array Name) (out : System.FilePath) (prims : System.FilePath)
    (excludeModules : Option System.FilePath) : IO UInt32 := do
  let primSet ← readPrims prims
  let exclMods ← readNameSet excludeModules
  let opts : Options := ({} : Options).set `maxHeartbeats (0 : Nat)
  unsafe enableInitializersExecution
  let env ← importModules (imports.map fun m => { module := m }) opts (loadExts := true)
    (level := .private)
  let modPos : Std.HashMap Name Nat :=
    env.header.moduleNames.foldl (init := {}) fun m n => m.insert n m.size
  let (rows, fallbacks) ← runMeta env opts do withoutExporting do
    let mut rows : Array (Nat × String × String) := #[]
    let mut st : St := { prims := primSet }
    for (c, ci) in env.constants.toList do
      if ci.isTheorem || ci.isCtor then continue
      let some m := moduleOf env c | continue
      if exclMods.contains m then continue
      let some res ← parserResult ci.type | continue
      unless res == ``Lean.Parser.Parser || res == ``Lean.Parser.TrailingParser do continue
      let ((cls, params), st') ← ((signatureOf c).run {}).run { st with owner := toString c }
      st := st'
      let j := Json.mkObj [("type", jstr "signature"), ("name", jname c), ("module", jname m),
        ("class", jstr cls), ("result", jname res), ("params", Json.arr params)]
      rows := rows.push (modPos.getD m 0, toString c, (numberNatives (toString c) j).compress)
    return (rows, st.fallbacks)
  let sorted := rows.qsort fun (a, n, _) (b, n', _) => a < b || (a == b && n < n')
  let (vals, skipped) ← runMeta env opts do withoutExporting do
    let mut vals : Array (Nat × String × String) := #[]
    let mut skipped : Nat := 0
    let mut st : St := { prims := primSet }
    for (c, ci) in env.constants.toList do
      let .defnInfo _ := ci | continue
      unless ci.levelParams.isEmpty do continue
      let some m := moduleOf env c | continue
      if exclMods.contains m then continue
      let ty ← (try whnfR ci.type catch _ => pure ci.type)
      unless ty.isConstOf ``Nat || ty.isConstOf ``String || ty.isConstOf ``Name ||
          ty.isConstOf ``Bool do continue
      let r ← tryCatchRuntimeEx
        (withTheReader Core.Context (fun ctx => { ctx with maxHeartbeats := 20000 * 1000 }) <|
          withCurrHeartbeats do
            let (j, st') ← ((closedScalar (mkConst c)).run {}).run { st with owner := toString c }
            pure (some (j, st')))
        (fun _ => pure none)
      match r with
      | some (some j, st') =>
        st := st'
        let line := Json.mkObj [("type", jstr "value"), ("name", jname c), ("module", jname m),
          ("value", j)]
        vals := vals.push (modPos.getD m 0, toString c, line.compress)
      | _ => skipped := skipped + 1
    return (vals, skipped)
  let sortedVals := vals.qsort fun (a, n, _) (b, n', _) => a < b || (a == b && n < n')
  writeLines out (sorted.map (·.2.2) ++ sortedVals.map (·.2.2))
  IO.println s!"COUNTS\tsignatures={rows.size}\tvalues={vals.size}\tvalues_skipped={skipped}\tfallbacks={fallbacks}"
  return if fallbacks == 0 then 0 else 3

end GD
