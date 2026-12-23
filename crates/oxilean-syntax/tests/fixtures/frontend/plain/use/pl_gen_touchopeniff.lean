-- W11 S4v, fifth run (finding A1): `ext_iff` after `attribute [ext]` through an explicit open.
-- The control (sixth run): no attribute, the name below the structure without parents is free
-- (Lean accepts it, the port registers it).
namespace N4
structure S4 where
  x : Nat
end N4
syntax (name := N4.S4.ext_iff) "zzE0" : term
#check (zzE0)
namespace N1
structure S where
  x : Nat
end N1
section
open N1 (S)
attribute [ext] S
end
syntax (name := N1.S.ext_iff) "zzE1b" : term
#check (zzE1b)
