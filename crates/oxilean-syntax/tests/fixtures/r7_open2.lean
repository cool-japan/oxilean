import Lean
open Lean Elab Command in
elab "#ctx" : command => do
  let s ← getScope
  logInfo m!"opens={s.openDecls.map toString}"
open Lean Elab Command in
elab "#isns " n:ident : command => do
  logInfo m!"isNamespace {n.getId} = {(← getEnv).isNamespace n.getId}"
open Lean Elab Command in
elab "#consts " n:ident : command => do
  let env ← getEnv
  let cs := env.constants.map₂.foldl (fun acc k _ => if n.getId.isPrefixOf k then acc.push k else acc) #[]
  logInfo m!"constants under {n.getId}: {cs.qsort (fun a b => a.toString < b.toString)}"
namespace E.C
def x : Nat := 5
def u : Nat := 6
end E.C
namespace D.C
def x : Nat := 4
end D.C
open E
namespace D
-- `C` names D.C (scope) and E.C (open declaration): both declare x
section
open C (x)
#ctx
end
-- only E.C declares u
section
open C (u)
#ctx
end
end D
coinductive CoA._x : Prop where
  | intro : CoA._x → CoA._x
#isns CoA
#isns CoA._x
#consts CoA
