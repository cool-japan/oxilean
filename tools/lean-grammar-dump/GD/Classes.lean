/-
GD.Classes: the type classes of an environment with what Lean records about their parameters,
every instance of the environment with the facts its synthesis order reads, the default
instances, and the definitions `isClass?` may unfold or reduce with the head they reach (side file
`<env>.classes.jsonl`; shipped as `data/core.classes.jsonl` of oxilean-syntax for
`--import Lean,Lake`; the reader is `oxilean_syntax::frontend::classes`).

The tool writes raw facts only; every decision (which positions are open, which instance of a
user is harmless) is the reader's, with its argument in the reader's module documentation.

One JSON record per line; classes, then instances, then default instances, then the definitions
not rigid at reducible transparency, each group sorted by `Name.toString` (instances by class, then name):

    {"type":"class","name":C,"params":[B…],"out":[I…],"semi_out":[I…]}
    {"type":"instance","name":D,"class":C,"prio":P,"scoped":N?,"binders":[[I…]…],
     "concl":[A…],"premises":[{"binder":I,"class":C?,"args":[A…]}…]}
    {"type":"default_instance","class":C,"instance":D,"prio":P}
    {"type":"reducible_type","name":D,"head":"class"|"var"|"stuck","class":C?}
    A = {"h":"v"|"r"|"d","c":K?,"v":[I…]}

* `class`: every constant `c` with `isClass env c` (`Lean/Class.lean:78`). `params`: the binder
  info of each parameter of the class's type (`forallTelescopeReducing`): `e` explicit, `i`
  implicit, `s` strict implicit, `c` instance implicit. `out`: `getOutParamPositions? env c`
  (`Lean/Class.lean:82`, the positions `preprocessOutParam` replaces by fresh metavariables,
  `Lean/Meta/SynthInstance.lean:804-846`). `semi_out`: the positions whose binder type is an
  application of `semiOutParam`, read exactly as `computeSynthOrder` reads them
  (`Lean/Meta/Instances.lean:236-245`).
* `instance`: every global instance in force after the import (the values of
  `instanceExtension`'s discrimination tree, `Lean/Meta/Instances.lean:172`, erased ones left
  out) and every scoped one (`scoped` = the namespace whose `open` puts it in force, the
  extension's `scopedEntries`). The instance's type is opened with `forallMetaTelescopeReducing`
  at reducible transparency, as `computeSynthOrder` does (`Lean/Meta/Instances.lean:230-260`);
  binder `I` is the `I`-th metavariable of that telescope. `binders[I]`: the binders occurring
  in the type of binder `I` (`assignMVarsIn` follows them, `Instances.lean:252-256`). `concl`:
  per argument of the conclusion (the class application after `whnf` at reducible
  transparency): the head of the argument after `whnf` at instances transparency (the
  transparency of type class resolution, `Lean/Meta/SynthInstance.lean:1261`): `v` a binder of
  the instance (a metavariable of the telescope); `r` a head the unifier of type class
  resolution never unfolds or reduces (an inductive type, a constructor, an axiom, an opaque
  constant, a definition or theorem whose reducibility status is neither `reducible` nor
  `instanceReducible` and which is no matcher and no projection function: `canUnfoldDefault`,
  `Lean/Meta/GetUnfoldableConst.lean:17-32`; a sort, a literal, a function type); `d` anything
  else (a definition that unfolds at instances transparency but did not reduce, a matcher, a
  projection, a recursor, a lambda: a head that may still reduce once a binder is assigned);
  `c` the head constant; `v` lists the binders occurring in the argument.
  `premises`: the instance-implicit binders in the instance's stored `synthOrder`
  (`InstanceEntry.synthOrder`, the order `computeSynthOrder` fixed when the instance was added),
  each with the class of its type (after `forallTelescopeReducing` and `whnf` at reducible
  transparency) and per argument the same record as `concl`.
* `default_instance`: the entries of `defaultInstanceExtension` (`Lean/Meta/Instances.lean:479-528`),
  per class with their priority.
* `reducible_type`: every definition that `isClassExpensive?` may unfold or reduce (reducibility
  status `reducible`, a matcher, a projection function: `rigidAtReducible` false), whatever its
  type, whose value (applied to fresh variables, its function type opened by
  `forallTelescopeReducing`, then `whnf`, all at reducible transparency, as `isClassExpensive?`
  does, `Lean/Meta/Basic.lean:1772-1774`) has a class (`class`), a variable (`var`) or a head that
  may still reduce (`stuck`: a matcher, recursor, projection or reducible definition applied to a
  variable, any non-constant form, or a failed computation) as head. A type whose head is such a
  definition may be a class; every other constant head is not (`isClassQuickConst?` answers
  `none` for every constant that is no definition and `undef` for a definition, and
  `isClassExpensive?` unfolds reducible ones only; step S4p, instance 3).
-/
import GD.Env
open Lean Meta

namespace GD

structure ClassesCfg where
  imports : Array Name
  out : System.FilePath
  command : String := ""

def binderInfoCode : BinderInfo → String
  | .default => "e"
  | .implicit => "i"
  | .strictImplicit => "s"
  | .instImplicit => "c"

/-- The indices in `mvars` of the metavariables occurring in `e`, sorted. -/
def classVarIdxs (mvars : Array Expr) (e : Expr) : MetaM (Array Nat) := do
  let e ← instantiateMVars e
  let ms ← getMVars e
  let mut out : Array Nat := #[]
  for m in ms do
    if let some i := mvars.findIdx? (fun x => x.mvarId! == m) then
      unless out.contains i do
        out := out.push i
  return out.qsort (· < ·)

def natsJson (xs : Array Nat) : Json := Json.arr (xs.map toJson)

/-- One argument of an instance's conclusion or of a premise: the head after `whnf` at
instances transparency and the binders occurring in it. -/
def classArgJson (mvars : Array Expr) (a : Expr) : MetaM Json := do
  let a ← instantiateMVars a
  let r ← withTransparency .instances (whnf a)
  let vs ← classVarIdxs mvars a
  let env ← getEnv
  let head : List (String × Json) := match r.getAppFn with
    | .mvar _ => [("h", jstr "v")]
    | .fvar _ => [("h", jstr "v")]
    | .const k _ =>
      -- rigid for type class resolution: a constant its unifier never unfolds or reduces at
      -- instances transparency (`canUnfoldDefault`, `Lean/Meta/GetUnfoldableConst.lean:17-32`:
      -- only `reducible` and `instanceReducible` unfold), which is not a matcher, a projection
      -- function or a recursor (reduced by `whnfCore` once their arguments are constructors)
      let status := getReducibilityStatusCore env k
      let unfolds := status == .reducible || status == .instanceReducible
      let rigid := match env.find? k with
        | some (.inductInfo _) | some (.ctorInfo _) | some (.axiomInfo _) | some (.opaqueInfo _) => true
        | some (.defnInfo _) | some (.thmInfo _) =>
          !unfolds && !(Meta.isMatcherCore env k) && !env.isProjectionFn k
        | _ => false
      [("h", jstr (if rigid then "r" else "d")), ("c", jname k)]
    | .sort _ | .lit _ | .forallE .. => [("h", jstr "r")]
    | _ => [("h", jstr "d")]
  return Json.mkObj (head ++ [("v", natsJson vs)])

/-- One instance; `none` when its conclusion is not an application of a constant. -/
def instanceRecord (env : Environment) (name : Name) (e : InstanceEntry) (scopedNs : Option Name) :
    MetaM (Option (Name × String)) := withReducible do
  let some ci := env.find? name | return none
  let (mvars, _, concl) ← forallMetaTelescopeReducing ci.type
  let concl ← whnf concl
  let some cls := concl.getAppFn.constName? | return none
  let concls ← concl.getAppArgs.mapM (classArgJson mvars)
  let binders ← mvars.mapM fun m => do classVarIdxs mvars (← inferType m)
  let mut premises : Array Json := #[]
  for j in e.synthOrder do
    let some m := mvars[j]? | continue
    let pty ← instantiateMVars (← inferType m)
    let p ← forallTelescopeReducing pty fun _ b => do
      let b ← whnf b
      let args ← b.getAppArgs.mapM (classArgJson mvars)
      let c := match b.getAppFn.constName? with
        | some c => jname c
        | none => Json.null
      return Json.mkObj [("binder", toJson j), ("class", c), ("args", Json.arr args)]
    premises := premises.push p
  let mut fields : List (String × Json) := [("type", jstr "instance"), ("name", jname name),
    ("class", jname cls), ("prio", toJson e.priority)]
  fields := fields ++ [("scoped", match scopedNs with | some ns => jname ns | none => Json.null)]
  fields := fields ++ [("binders", Json.arr (binders.map natsJson)), ("concl", Json.arr concls),
    ("premises", Json.arr premises)]
  return some (cls, (Json.mkObj fields).compress)

/-- One class. -/
def classRecord (env : Environment) (c : Name) (ci : ConstantInfo) : MetaM String :=
  forallTelescopeReducing ci.type fun args _ => do
    let mut bis : Array Json := #[]
    let mut semi : Array Nat := #[]
    for arg in args, i in *...args.size do
      bis := bis.push (jstr (binderInfoCode (← arg.fvarId!.getDecl).binderInfo))
      if (← inferType arg).isAppOf ``semiOutParam then
        semi := semi.push i
    let out := (getOutParamPositions? env c).getD #[]
    return (Json.mkObj [("type", jstr "class"), ("name", jname c), ("params", Json.arr bis),
      ("out", natsJson out), ("semi_out", natsJson semi)]).compress

/-- Whether `isClassExpensive?` (`Lean/Meta/Basic.lean:1772-1774`: `whnf` under `withReducible`)
never reduces an application headed by the constant `k`, whatever its arguments: an inductive
type, a constructor, an axiom, an opaque constant, a theorem, or a definition whose
reducibility status is not `reducible` and which is no matcher (`whnfMatcher` reduces matchers
at reducible transparency, `Lean/Meta/WHNF.lean:532-545`) and no projection function. A
recursor or `Quot` constant reduces once its major argument is a constructor. -/
def rigidAtReducible (env : Environment) (k : Name) : Bool :=
  match env.find? k with
  | some (.inductInfo _) | some (.ctorInfo _) | some (.axiomInfo _) | some (.opaqueInfo _)
  | some (.thmInfo _) => true
  | some (.defnInfo _) =>
    getReducibilityStatusCore env k != .reducible && !(Meta.isMatcherCore env k) &&
      !env.isProjectionFn k
  | _ => false

/-- A definition that `isClassExpensive?` may unfold or reduce (not `rigidAtReducible`), with
the head of its unfolding: its value applied to fresh variables (its type opened by
`forallTelescopeReducing`), then `whnf`, the result's function type opened again, all at
reducible transparency, as `isClassExpensive?` does. `class`: a class; `var`: a variable (the
answer depends on the arguments); `stuck`: a head that may still reduce once the variables are
instantiated (a matcher, recursor, projection or reducible definition applied to a variable, a
projection, a lambda, any other form), or the computation failed. No record: the head is a
constant `rigidAtReducible` that is no class, a sort, a literal, so the application is no
class whatever its arguments. -/
def reducibleTypeRecord (env : Environment) (c : Name) (ci : ConstantInfo) : MetaM (Option String) := do
  let mk (head : String) (cls : Option Name) : Option String :=
    some (Json.mkObj ([("type", jstr "reducible_type"), ("name", jname c), ("head", jstr head)] ++
      (match cls with | some k => [("class", jname k)] | none => []))).compress
  try
    withReducible do
      forallTelescopeReducing ci.type fun xs _ => do
        let v := mkAppN (mkConst c (ci.levelParams.map mkLevelParam)) xs
        let v ← whnf v
        forallTelescopeReducing v fun _ body => do
          let body ← whnf body
          match body.getAppFn with
          | .const k _ =>
            if isClass env k then return mk "class" (some k)
            else if rigidAtReducible env k then return none
            else return mk "stuck" none
          | .fvar _ | .mvar _ => return mk "var" none
          | .sort _ | .lit _ => return none
          | _ => return mk "stuck" none
  catch _ => return mk "stuck" none

unsafe def dumpClassesUnsafe (cfg : ClassesCfg) : IO UInt32 := do
  let mut opts : Options := {}
  opts := opts.set `maxHeartbeats (0 : Nat)
  enableInitializersExecution
  let env ← importModules (cfg.imports.map fun m => { module := m }) opts (loadExts := true)
    (level := .private)
  let byName : Name → Name → Bool := fun a b => toString a < toString b
  -- classes and the definitions not rigid at reducible transparency
  let mut classNames : Array Name := #[]
  let mut reducibles : Array Name := #[]
  for (c, ci) in env.constants.toList do
    if isClass env c then
      classNames := classNames.push c
    else if ci matches .defnInfo _ then
      -- every definition `isClassExpensive?` may unfold or reduce (S4p, instance 3: matchers and
      -- projection functions too, whatever the type: a polymorphic definition or a class
      -- projection may produce a class from concrete arguments)
      if !(rigidAtReducible env c) then
        reducibles := reducibles.push c
  classNames := classNames.qsort byName
  reducibles := reducibles.qsort byName
  let classLines ← runMeta env opts do
    classNames.filterMapM fun c => do
      match env.find? c with
      | some ci => return some (← classRecord env c ci)
      | none => return none
  let reducibleLines ← runMeta env opts do
    reducibles.filterMapM fun c => do
      match env.find? c with
      | some ci =>
        reducibleTypeRecord env c ci
      | none => return none
  -- instances: global (erased ones left out), then scoped by namespace
  let st := Meta.instanceExtension.getState env
  let mut seen : NameSet := {}
  let mut entries : Array (Name × InstanceEntry × Option Name) := #[]
  for e in st.discrTree.values do
    if let some n := e.globalName? then
      unless st.erased.contains n || seen.contains n do
        seen := seen.insert n
        entries := entries.push (n, e, none)
  let sst := Meta.instanceExtension.ext.getState (asyncMode := .local) env
  for (ns, es) in sst.scopedEntries.map.toList do
    for e in es.toArray do
      if let some n := e.globalName? then
        entries := entries.push (n, e, some ns)
  let mut unreadable : Nat := 0
  let mut recs : Array (Name × Name × String) := #[]
  for (n, e, ns) in entries do
    let r ← runMeta env opts do
      try instanceRecord env n e ns catch _ => return none
    match r with
    | some (cls, line) => recs := recs.push (cls, n, line)
    | none => unreadable := unreadable + 1
  recs := recs.qsort fun a b =>
    toString a.1 < toString b.1 || (toString a.1 == toString b.1 &&
      (toString a.2.1 < toString b.2.1 || (toString a.2.1 == toString b.2.1 && a.2.2 < b.2.2)))
  -- default instances
  let dst := Meta.defaultInstanceExtension.getState env
  let mut defaults : Array (Name × Name × Nat) := #[]
  for (cls, ds) in dst.defaultInstances.toList do
    for (d, p) in ds do
      defaults := defaults.push (cls, d, p)
  defaults := defaults.qsort fun a b =>
    toString a.1 < toString b.1 || (toString a.1 == toString b.1 &&
      (toString a.2.1 < toString b.2.1 || (toString a.2.1 == toString b.2.1 && a.2.2 < b.2.2)))
  let defaultLines := defaults.map fun (cls, d, p) =>
    (Json.mkObj [("type", jstr "default_instance"), ("class", jname cls), ("instance", jname d),
      ("prio", toJson p)]).compress
  writeLines cfg.out (classLines ++ recs.map (·.2.2) ++ defaultLines ++ reducibleLines)
  let nScoped := recs.foldl (fun k r => if (r.2.2.splitOn "\"scoped\":null").length > 1 then k else k + 1) 0
  IO.println s!"COUNTS\tclasses={classLines.size}\tinstances={recs.size}\tscoped={nScoped}\tunreadable={unreadable}\tdefault_instances={defaultLines.size}\treducible_types={reducibleLines.size}\treducible_defs={reducibles.size}"
  IO.println s!"COMMAND\t{cfg.command}"
  return if unreadable == 0 then 0 else 4

@[implemented_by dumpClassesUnsafe]
opaque dumpClasses (cfg : ClassesCfg) : IO UInt32

end GD
