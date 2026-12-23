-- W11 S4v, sixth run (finding F2): the same with the parent Lean takes reached through an
-- explicit open. `M.P` is refused by Lean (`M.P.x` exists), so `extends P` inside `M` is
-- `N.P` by `open N (P)`; the port holds `M.P` and cannot know: no record, the wide rule.
-- Lean: `M.R.Glob` (inherited from `N.P`) is refused, `M.R.Other` registers.
namespace N
structure P where
  Glob : Nat
end N
namespace M
theorem P.x : True := trivial
structure P where
  x : Nat
open N (P)
structure R extends P where
  y : Nat
end M
syntax (name := M.R.Glob) "zzR2" : term
#check (zzR2)
syntax (name := M.R.Other) "zzR3" : term
#check (zzR3)
#check @M.R.toP
