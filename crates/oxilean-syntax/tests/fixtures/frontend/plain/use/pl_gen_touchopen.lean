-- W11 S4v, fifth run (finding A1): the target of a declaring attribute is resolved as an
-- identifier, through an explicit open as well. The control first: no attribute, the name
-- below the structure without parents is free.
namespace N4
structure S4 where
  x : Nat
end N4
syntax (name := N4.S4.ext) "zzE0" : term
#check (zzE0)
namespace N1
structure S where
  x : Nat
end N1
section
open N1 (S)
attribute [ext] S
end
syntax (name := N1.S.ext) "zzE1" : term
#check (zzE1)
