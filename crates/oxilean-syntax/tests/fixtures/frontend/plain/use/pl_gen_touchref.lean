-- W11 S4v, sixth run (finding F1 of the check of the fifth run, probe R1 case B with its
-- control C0): inside `namespace Q` a declaration `Glob` that Lean refuses (an inherited field
-- of `Q`; no constant `Q.Glob` in Lean) is held by the port. `attribute [ext] Glob` then
-- resolves in Lean through `open N2 (Glob)` and declares `N2.Glob.ext`. The touched set takes
-- every name Lean's resolution can ask, whatever the port holds. The control first: no
-- attribute, the name below the structure without parents is free.
namespace N4
structure S4 where
  x : Nat
end N4
syntax (name := N4.S4.ext) "zzC0" : term
#check (zzC0)
structure P where
  Glob : Nat
structure Q extends P where
  y : Nat
namespace N2
structure Glob where
  x : Nat
end N2
namespace Q
theorem Glob : True := trivial
open N2 (Glob)
attribute [ext] Glob
end Q
syntax (name := N2.Glob.ext) "zzB1" : term
#check (zzB1)
