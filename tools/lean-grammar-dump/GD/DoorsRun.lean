/-
GD.DoorsRun: the RUN GRAPH of round six (finding F1 of the fifth review).

The registry and writer search may follow only code that a function RUNS when it runs, never a
function VALUE it only passes on or stores. On the IR (Lean/Compiler/IR/Basic.lean:181-205):

* `fap c ys` (full application) is a CALL: c runs. It is a run edge.
* `pap c ys` (partial application) MAKES a function value (a closure capturing ys); c does not run
  there. It becomes a run edge only when that value is APPLIED (below).
* `ap x ys` applies the closure held by x: whatever x may hold runs; the arguments ys are given to
  code the tool does not know, so they count as applied too (the safe side).
* `proj`, `uproj`, `sproj`, `box`, `unbox` and the parameters of a join point (`jmp j ys`) carry a
  value on: the result holds what the argument holds (alias).
* `ctor` / `reuse` STORE their arguments in a new object: the object does not count as holding them
  (stored, not run), except for `ret`: a value returned inside one constructor level (an
  `EStateM.Result.ok`, a pair) counts as applied (the safe side; it covers function-valued
  constants and IO actions that return a closure).
* `set`, `uset`, `sset` store; `case`, `inc`, `dec`, `del`, `mdata`, `isShared`, `reset`, `lit`
  hold nothing.

A value v is APPLIED in a function h when (to a fixed point over the whole IR): `ap v` occurs in h;
v is an argument of an `ap`; v is returned (directly or one constructor level down); v is argument
j of a `fap c` where c applies its parameter j; v is captured at position k of a pap whose own value
is applied and whose target applies its parameter k. A parameter of h is applied when the value it
holds is. A declaration without a body (an `extern`, an opaque without IR body) applies every
parameter (the safe side), except the store-only externs of `storeOnly` (each with its source line),
which only put their arguments into a cell or an array.

The run edges of h: every `fap` callee, every pap target whose value is applied in h. The search
does not see a value that is stored in a constructor and later projected and applied INSIDE the
same run (premise RUN-STORE): a stored field runs when a reader takes it, at the time the `reg` rows
record.
-/
import GD.DoorsCore
open Lean Lean.IR

namespace GD.Doors

/-- Externs whose arguments are stored, not run (round six, F1), with their declarations
(lean-4.37.0-rc1/src/lean): `ST.Prim.mkRef` Init/System/ST.lean:190-191, `ST.Prim.Ref.swap`
:194-195, `ST.Prim.Ref.put` :198-199, `Array.push` Init/Prelude.lean:3494-3495, `Array.uset`
Init/Data/Array/Basic.lean:192-193, `Array.replicate` Init/Data/Array/Basic.lean:249-250. -/
def storeOnly : List Name := [``ST.Prim.mkRef, ``ST.Prim.Ref.swap, ``ST.Prim.Ref.put, ``Array.push,
  ``Array.uset, ``Array.replicate]

/-- The facts of one body that the run graph needs (variables by index). -/
structure RFn where
  params : Array Nat := #[]
  faps : Array (Name × Array (Option Nat)) := #[]
  paps : Array (Nat × Name × Array (Option Nat)) := #[]
  aps : Array (Nat × Array (Option Nat)) := #[]
  alias : Array (Nat × Nat) := #[]              -- (y, x): y holds what x holds
  ctors : Array (Nat × Array Nat) := #[]        -- y := ctor ys
  jps : Array (Nat × Array Nat) := #[]          -- join point, its parameters
  jmps : Array (Nat × Array (Option Nat)) := #[]
  rets : Array Nat := #[]
  deriving Inhabited

def argVar : Arg → Option Nat
  | .var x => some x.idx
  | _ => none

partial def rfnCollect (b : FnBody) (acc : RFn) : RFn :=
  match b with
  | .vdecl x _ e k =>
    let acc := match e with
      | .fap c ys => { acc with faps := acc.faps.push (c, ys.map argVar) }
      | .pap c ys => { acc with paps := acc.paps.push (x.idx, c, ys.map argVar) }
      | .ap y ys => { acc with aps := acc.aps.push (y.idx, ys.map argVar) }
      | .proj _ y | .uproj _ y | .sproj _ _ y | .box _ y | .unbox y =>
        { acc with alias := acc.alias.push (x.idx, y.idx) }
      | .ctor _ ys | .reuse _ _ _ ys => { acc with ctors := acc.ctors.push (x.idx, ys.filterMap argVar) }
      | _ => acc
    rfnCollect k acc
  | .jdecl j ys v k =>
    let acc := { acc with jps := acc.jps.push (j.idx, ys.map (·.x.idx)) }
    rfnCollect k (rfnCollect v acc)
  | .jmp j ys => { acc with jmps := acc.jmps.push (j.idx, ys.map argVar) }
  | .case _ _ _ alts => alts.foldl (fun a alt => rfnCollect alt.body a) acc
  | .ret (.var x) => { acc with rets := acc.rets.push x.idx }
  | .ret _ | .unreachable => acc
  | other => rfnCollect other.body acc

def rfnOf (xs : Array Param) (b : FnBody) : RFn :=
  rfnCollect b { params := xs.map (·.x.idx) }

/-- One body under a summary `applies c j` (does c apply its parameter j): which of its own
parameters it applies, and the pap targets it runs. Sources: parameter k = 2k, pap number q = 2q+1. -/
def rfnApplied (f : RFn) (applies : Name → Nat → Bool) : Array Bool × Array Name := Id.run do
  let mut src : Std.HashMap Nat (Array Nat) := {}
  for i in [0:f.params.size] do
    let v := f.params[i]!
    src := src.insert v ((src.getD v #[]).push (2 * i))
  for i in [0:f.paps.size] do
    let (x, _, _) := f.paps[i]!
    src := src.insert x ((src.getD x #[]).push (2 * i + 1))
  let mut edges : Array (Nat × Nat) := f.alias
  for (j, args) in f.jmps do
    for (jj, ps) in f.jps do
      if jj == j then
        for i in [0:min ps.size args.size] do
          if let some a := args[i]! then edges := edges.push (ps[i]!, a)
  let mut ch := true
  while ch do
    ch := false
    for (y, x) in edges do
      let sx := src.getD x #[]
      let sy := src.getD y #[]
      let add := sx.filter (fun s => !sy.contains s)
      unless add.isEmpty do src := src.insert y (sy ++ add); ch := true
  let srcOf := fun (o : Option Nat) => match o with
    | some v => src.getD v #[]
    | none => #[]
  let mut queue : Array Nat := #[]
  for (x, ys) in f.aps do
    queue := queue ++ src.getD x #[]
    for y in ys do queue := queue ++ srcOf y
  for (c, ys) in f.faps do
    for j in [0:ys.size] do
      if applies c j then queue := queue ++ srcOf ys[j]!
  for r in f.rets do
    queue := queue ++ src.getD r #[]
    for (y, zs) in f.ctors do
      if y == r then
        for z in zs do queue := queue ++ src.getD z #[]
  let mut done : Std.HashSet Nat := {}
  let mut pApplied := Array.replicate f.params.size false
  let mut runs : Array Name := #[]
  let mut qi := 0
  while h : qi < queue.size do
    let s := queue[qi]
    qi := qi + 1
    if done.contains s then continue
    done := done.insert s
    if s % 2 == 0 then
      pApplied := pApplied.set! (s / 2) true
    else
      let (_, g, caps) := f.paps[s / 2]!
      unless runs.contains g do runs := runs.push g
      for k in [0:caps.size] do
        if applies g k then queue := queue ++ srcOf caps[k]!
  return (pApplied, runs)

/-- The run graph to a fixed point of the parameter summaries. `bodies`: every IR declaration with
a body; a callee without one applies all its parameters unless it is in `storeOnly`. Returns the
run edges of every body (fap callees first, then the applied pap targets) and the rounds. -/
def runGraph (bodies : Array (Name × RFn)) (storeList : List Name := storeOnly) :
    Std.HashMap Name (Array Name) × Nat := Id.run do
  let store : NameSet := storeList.foldl (·.insert ·) {}
  let mut summ : Std.HashMap Name (Array Bool) := {}
  for (n, f) in bodies do summ := summ.insert n (Array.replicate f.params.size false)
  let mut rounds := 0
  let mut changed := true
  while changed do
    changed := false
    rounds := rounds + 1
    let summ0 := summ
    let applies := fun (c : Name) (j : Nat) => match summ0.get? c with
      | some ps => ps.getD j false
      | none => !store.contains c
    for (n, f) in bodies do
      let (ps, _) := rfnApplied f applies
      let old := summ.getD n #[]
      if (List.range ps.size).any (fun i => ps[i]! && !(old.getD i false)) then
        summ := summ.insert n ((List.range ps.size).toArray.map fun i => ps[i]! || old.getD i false)
        changed := true
  let summF := summ
  let applies := fun (c : Name) (j : Nat) => match summF.get? c with
    | some ps => ps.getD j false
    | none => !store.contains c
  let mut out : Std.HashMap Name (Array Name) := {}
  for (n, f) in bodies do
    let (_, runs) := rfnApplied f applies
    let mut es : Array Name := #[]
    for (c, _) in f.faps do
      unless es.contains c do es := es.push c
    for g in runs do
      unless es.contains g do es := es.push g
    out := out.insert n es
  return (out, rounds)

/-- The self-test on a hand-made graph (run at the start of every run; a failure is an ERROR line
and exit 4): `initStore` passes a pap of `tStore` to `keep`, which only stores it (in a ctor, and
directly through the store-only `ST.Prim.Ref.swap`): not followed; `initCall` passes a pap of `tCall` to `callIt`, which
applies its parameter: followed; `initAp` applies its own pap of `tAp`: followed; `initVia` passes
a pap of `tVia` to `relay`, which hands it on to `callIt` through a join point: followed. The planted
gate (`DOORS_PLANT=selftest-store`) drops `ST.Prim.Ref.swap` from the store-only list. -/
def runGraphSelfTest (storeList : List Name := storeOnly) : Array String := Id.run do
  let keep : RFn := { params := #[0, 1], ctors := #[(2, #[1])], faps := #[(``ST.Prim.Ref.swap, #[some 0, some 2]), (``ST.Prim.Ref.swap, #[some 0, some 1])] }
  let callIt : RFn := { params := #[0], aps := #[(0, #[])] }
  let relay : RFn := { params := #[0], jps := #[(9, #[3])], jmps := #[(9, #[some 0])], faps := #[(`T.callIt, #[some 3])] }
  let initStore : RFn := { paps := #[(1, `T.tStore, #[])], faps := #[(`T.keep, #[some 0, some 1])] }
  let initCall : RFn := { paps := #[(1, `T.tCall, #[])], faps := #[(`T.callIt, #[some 1])] }
  let initAp : RFn := { paps := #[(1, `T.tAp, #[])], aps := #[(1, #[])] }
  let initVia : RFn := { paps := #[(1, `T.tVia, #[])], faps := #[(`T.relay, #[some 1])] }
  let (g, _) := runGraph #[(`T.keep, keep), (`T.callIt, callIt), (`T.relay, relay),
    (`T.initStore, initStore), (`T.initCall, initCall), (`T.initAp, initAp), (`T.initVia, initVia)] storeList
  let mut errs : Array String := #[]
  if (g.getD `T.initStore #[]).contains `T.tStore then errs := errs.push "stored value followed (initStore -> tStore)"
  unless (g.getD `T.initCall #[]).contains `T.tCall do errs := errs.push "applied value lost (initCall -> tCall)"
  unless (g.getD `T.initAp #[]).contains `T.tAp do errs := errs.push "applied value lost (initAp -> tAp)"
  unless (g.getD `T.initVia #[]).contains `T.tVia do errs := errs.push "applied value lost through a join point (initVia -> tVia)"
  unless (g.getD `T.initStore #[]).contains `T.keep do errs := errs.push "call edge lost (initStore -> keep)"
  return errs

end GD.Doors
