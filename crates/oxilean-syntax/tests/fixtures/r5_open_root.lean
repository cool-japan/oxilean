import Lean
open Lean Elab Command in
elab "#ctx" : command => do
  let s ← getScope
  logInfo m!"ns={s.currNamespace} depth={(← get).scopes.length} opens={s.openDecls.map toString} anon_is_ns={(← getEnv).isNamespace .anonymous}"
#ctx
open _root_
#ctx
#eval "ok-open-root"
section
open _root_ in
#ctx
end
namespace A.B
end A.B
open _root_.A in
#ctx
open _root_.A
#ctx
