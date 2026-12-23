-- W11 S4v, seventh run (finding B1-F1, the parent): the port holds `M.P` from the summary of
-- PlGenB, which was written from the module's text; Lean refused that declaration under
-- `#guard_msgs`, so inside `M` the parent `P` is the root `P` and `M.R` inherits `Glob`. A
-- constant of such a summary is doubtful: with the root `P` as another candidate no record
-- is made (the wide rule below `M.R`). Control: `RB` extends the summary's structure `SB`,
-- the only candidate: the record is made and `RB.Other` registers; `M.R.Other` (accepted by
-- Lean) stands after the refused name.
import PlGenB
structure RB extends SB where
  c : Nat
syntax (name := RB.Other) "zzC0" : term
#check (zzC0)
namespace M
structure R extends P where
  y : Nat
end M
syntax (name := M.R.Glob) "zzR1" : term
#check (zzR1)
syntax (name := M.R.Other) "zzR0" : term
#check (zzR0)
#check @M.R.toP
#check @M.P
#check okA
