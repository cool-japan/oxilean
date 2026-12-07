/-
LD.MacroCalls: every call of a macro while a file is elaborated, including the calls inside failed
and backtracked alternatives (gatekeeper GK-7; plan D5, D6).

Which route sees every expansion (decided from Lean's source, v4.37.0-rc1):
* the info tree does not: a tactic alternative that fails is undone with
  `SavedState.restore (restoreInfo := true)` (`Lean/Elab/Tactic/Basic.lean:229-258`), which drops
  its info nodes, so the macro expansions inside it vanish;
* `trace.Elab.step` survives backtracking (`Term.SavedState.restore` keeps the trace state,
  `Lean/Elab/Term/TermElabM.lean:424-431`; `Core.SavedState.restore` does not touch it,
  `Lean/CoreM.lean:610`) but traces only term steps (`elabTermAux`, `TermElabM.lean:1946`) and
  tactic steps (`evalTactic`, `Tactic/Basic.lean:215`): command macros
  (`Command.lean:794`), the macros a macro runs itself (`Macro.expandMacro?`, `liftMacroM`,
  `Lean/Elab/Util.lean:190-197`), pattern expansion (`expandMacros`, `Util.lean:194`) and probes
  such as `Do/InferControlInfo.lean:136` are not traced;
* every one of these paths calls the `value` of a `macroAttribute` entry: `expandMacroImpl?`
  (`Util.lean:160-171`, used by terms, commands, `expandMacros`, the macro methods and the `do`
  probes), the tactic loop `expandEval` (`adaptMacro m.value stx`, `Tactic/Basic.lean:265`) and
  its copy in `Lean/Elab/Tactic/Grind/Basic.lean:165`.
So the calls are recorded at the entry values: after the header is processed, every
`macroAttribute` entry of the environment (every level of the scope stack and every scoped entry
not yet activated; the builtin macros are in the same table through `mkInitial`,
`Lean/KeyedDeclsAttribute.lean:122`) gets a value that runs the original one and appends one record
to a log: the entry's declaration and key, whether it is builtin, the syntax it was given (kind,
range, original or synthetic) and the outcome (`ok`, `unsupported` = the macro declined with
`Macro.Exception.unsupportedSyntax`, `error`). The macro's result is returned unchanged.

Not covered, and counted by the caller: macros that the measured file itself declares (their
entries are added after the wrapping). The wrapping is used only with `Elab.async false`; the info
trees it is compared with are complete only then.
-/
import Lean
open Lean Elab

namespace LD.MacroCalls

/-- One call of a macro entry's value. -/
structure CallRec where
  decl : Name
  key : Name
  builtin : Bool
  kind : Name
  pos? : Option Nat
  tail? : Option Nat
  original : Bool
  status : String

/-- The calls while recording is on. -/
structure Log where
  calls : IO.Ref (Array CallRec)
  active : IO.Ref Bool

def Log.new : IO Log := do
  return { calls := ← IO.mkRef #[], active := ← IO.mkRef true }

/-- Record `r` (when the log is active) and return `res`. The result is returned through the IO
action, so the record cannot be dropped as dead code. -/
@[noinline] unsafe def recordUnsafe (log : Log) (r : CallRec) (res : α) : α :=
  unsafeBaseIO do
    if ← log.active.get then log.calls.modify (·.push r)
    pure res

/-- The recording value of an entry: the original macro, run as Lean runs it, then one record. -/
unsafe def wrapUnsafe (log : Log) (decl key : Name) (builtin : Bool) (m : Macro) : Macro :=
  fun stx ctx s =>
    let res := m stx ctx s
    let status := match res with
      | .ok .. => "ok"
      | .error .unsupportedSyntax _ => "unsupported"
      | .error .. => "error"
    let r : CallRec := {
      decl, key, builtin, kind := stx.getKind,
      pos? := (stx.getPos? (canonicalOnly := false)).map (·.byteIdx),
      tail? := (stx.getTailPos? (canonicalOnly := false)).map (·.byteIdx),
      original := stx.getHeadInfo matches .original ..,
      status }
    recordUnsafe log r res

/-- Logically the identity; at run time `wrapUnsafe`. -/
@[implemented_by wrapUnsafe]
def wrap (_log : Log) (_decl _key : Name) (_builtin : Bool) (m : Macro) : Macro := m

def wrapEntry (log : Log) (e : KeyedDeclsAttribute.AttributeEntry Macro) :
    KeyedDeclsAttribute.AttributeEntry Macro :=
  { e with value := wrap log e.declName e.key e.isBuiltin e.value }

def wrapTable (log : Log) (t : KeyedDeclsAttribute.Table Macro) : KeyedDeclsAttribute.Table Macro :=
  let f := fun (es : List (KeyedDeclsAttribute.AttributeEntry Macro)) => es.map (wrapEntry log)
  { stage₁ := t.stage₁
    map₁ := t.map₁.fold (fun acc k v => acc.insert k (f v)) {}
    map₂ := t.map₂.map f }

def wrapState (log : Log) (s : KeyedDeclsAttribute.ExtensionState Macro) :
    KeyedDeclsAttribute.ExtensionState Macro :=
  { s with table := wrapTable log s.table }

/-- The environment with every `macroAttribute` entry recording its calls into `log`; also the
number of entries wrapped (table entries of every scope level, scoped entries). -/
def install (log : Log) (env : Environment) : Environment × Nat × Nat := Id.run do
  let ext := macroAttribute.ext.ext
  let st := ext.getState (asyncMode := .local) env
  let mut nTable := 0
  for lvl in st.stateStack do
    nTable := nTable + lvl.state.table.fold (fun n _ es => n + es.length) 0
  let nScoped := st.scopedEntries.map.fold (fun n _ es => n + es.size) 0
  let env := ext.modifyState (asyncMode := .local) (bumpGen := false) (log := .unlogged) env fun s =>
    let scopedMap : SMap Name (PArray (KeyedDeclsAttribute.AttributeEntry Macro)) :=
      s.scopedEntries.map.fold (fun acc k v => acc.insert k (v.map (wrapEntry log))) {}
    { s with
      stateStack := s.stateStack.map fun lvl => { lvl with state := wrapState log lvl.state }
      scopedEntries := { map := scopedMap } }
  return (env, nTable, nScoped)

end LD.MacroCalls
