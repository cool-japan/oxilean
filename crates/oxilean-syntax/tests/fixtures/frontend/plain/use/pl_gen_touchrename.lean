-- W11 S4v, fifth run (finding A1): the target of a declaring attribute through
-- `open ... renaming`.
-- The control (sixth run): no attribute, the name below the structure without parents is free
-- (Lean accepts it, the port registers it).
namespace N4
structure S4 where
  x : Nat
end N4
syntax (name := N4.S4.ext) "zzE0" : term
#check (zzE0)
namespace N3
structure S3 where
  x : Nat
end N3
section
open N3 renaming S3 → R3
attribute [ext] R3
end
syntax (name := N3.S3.ext) "zzE3" : term
#check (zzE3)
