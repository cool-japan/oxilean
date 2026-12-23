-- W11 S4v, seventh run (finding F-a1 of the check of the sixth run, its probe P1, case A): the
-- open table. `N.Glob` is refused by Lean (`Glob` is an inherited field of the structure `N`),
-- so Lean's `open N (Glob)` falls back to its resolution of `N.Glob` and finds `Z.N.Glob`
-- through the alias `O.N.Glob`; the port holds `N.Glob` and opens that. `attribute [ext] Glob`
-- declares `Z.N.Glob.ext` in Lean. Controls: `N4.S4.ext` (no attribute) and `Z.N.Glob.Other`
-- register; `Z.N.Glob.other` (accepted by Lean) stands after the refused name.
namespace N4
structure S4 where
  x : Nat
end N4
syntax (name := N4.S4.ext) "zzC0" : term
#check (zzC0)
structure P where
  Glob : Nat
structure N extends P where
  y : Nat
namespace N
theorem Glob : True := trivial
end N
structure Z.N.Glob where
  a : Nat
namespace O
export Z (N.Glob)
end O
open O
open N (Glob)
attribute [ext] Glob
syntax (name := Z.N.Glob.Other) "zzC1" : term
#check (zzC1)
syntax (name := Z.N.Glob.ext) "zzA1" : term
#check (zzA1)
syntax (name := Z.N.Glob.other) "zzC2" : term
#check (zzC2)
#check @Z.N.Glob.ext
