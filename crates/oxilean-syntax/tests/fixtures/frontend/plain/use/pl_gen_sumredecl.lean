-- W11 S4v, seventh run (finding B1-F1, the importer's own declaration): the port holds `M.P`
-- from the summary of PlGenB (written from text); Lean refused it there under `#guard_msgs`,
-- so Lean ACCEPTS this file's `structure M.P` and its field `M.P.z` exists. A hit on a
-- constant of such a summary at a declaring site is the named gap, never Lean's refusal.
-- Control: `M.Q` (a name no module declares) is entered and `M.Q.Other` registers.
import PlGenB
namespace M
structure Q where
  z : Nat
end M
syntax (name := M.Q.Other) "zzQ0" : term
#check (zzQ0)
namespace M
structure P where
  z : Nat
end M
syntax (name := M.P.z) "zz" : term
#check (zz)
#check @M.P.z
