-- W11 S4v, seventh run (finding F-a1 of the check of the sixth run, its probe P1, case B): the
-- alias table. `M.Glob2` is refused by Lean (an inherited field of the structure `M`), so
-- Lean's `export M (Glob2)` inside `B` falls back to its resolution of `M.Glob2` and makes the
-- alias `B.Glob2 ↦ W.M.Glob2` (through the alias `O2.M.Glob2`); the port's alias points at the
-- refused `M.Glob2`. `attribute [ext] Glob2` declares `W.M.Glob2.ext` in Lean. Controls:
-- `N4.S4.ext` (no attribute) and `W.M.Glob2.Other` register; `W.M.Glob2.other` (accepted by
-- Lean) stands after the refused name.
namespace N4
structure S4 where
  x : Nat
end N4
syntax (name := N4.S4.ext) "zzC0" : term
#check (zzC0)
structure P2 where
  Glob2 : Nat
structure M extends P2 where
  y : Nat
namespace M
theorem Glob2 : True := trivial
end M
structure W.M.Glob2 where
  a : Nat
namespace O2
export W (M.Glob2)
end O2
open O2
namespace B
export M (Glob2)
attribute [ext] Glob2
end B
syntax (name := W.M.Glob2.Other) "zzC1" : term
#check (zzC1)
syntax (name := W.M.Glob2.ext) "zzB1" : term
#check (zzB1)
syntax (name := W.M.Glob2.other) "zzC2" : term
#check (zzC2)
#check @W.M.Glob2.ext
