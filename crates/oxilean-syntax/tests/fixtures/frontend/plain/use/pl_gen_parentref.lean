-- W11 S4v, sixth run (finding F2 of the check of the fifth run, probe R2): inside `namespace M`
-- a `structure P` that Lean refuses (its field projection `M.P.x` exists already) hides the
-- root `P` that Lean's resolution of `extends P` reaches (`M.R.toP : M.R → P`). The port holds
-- `M.P`, so it cannot know which parent Lean took: no record, every name below `M.R` in
-- doubt. Lean: the inherited field `M.R.Glob` of the root `P` is refused, `M.R.Other`
-- registers, `M.R.x` is no constant.
structure P where
  Glob : Nat
namespace M
theorem P.x : True := trivial
structure P where
  x : Nat
structure R extends P where
  y : Nat
end M
syntax (name := M.R.Glob) "zzR1" : term
#check (zzR1)
syntax (name := M.R.Other) "zzR0" : term
#check (zzR0)
#check @M.R.toP
#check @M.R.x
