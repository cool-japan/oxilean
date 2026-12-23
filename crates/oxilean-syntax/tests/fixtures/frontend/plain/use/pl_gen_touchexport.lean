-- W11 S4v, fifth run (finding A1): the target of a declaring attribute through an `export`
-- alias.
-- The control (sixth run): no attribute, the name below the structure without parents is free
-- (Lean accepts it, the port registers it).
namespace N4
structure S4 where
  x : Nat
end N4
syntax (name := N4.S4.ext) "zzE0" : term
#check (zzE0)
namespace N2
structure S2 where
  x : Nat
end N2
export N2 (S2)
attribute [ext] S2
syntax (name := N2.S2.ext) "zzE2" : term
#check (zzE2)
