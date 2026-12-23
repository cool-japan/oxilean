-- W11 S4v, fifth run (finding A1, case F): `deriving instance DecidableEq` on an enumeration
-- through an explicit open declares `N5.E5.ofNat` (on the inductive list already).
-- The control (sixth run): a name below an enumeration that no generator makes is free (Lean
-- accepts it, the port registers it; `ofNat` itself is on the inductive list, never free).
namespace N4
inductive E4 where
  | a | b
end N4
syntax (name := N4.E4.free_name) "zzF0" : term
#check (zzF0)
namespace N5
inductive E5 where
  | a | b
end N5
section
open N5 (E5)
deriving instance DecidableEq for E5
end
syntax (name := N5.E5.ofNat) "zzF" : term
#check (zzF)
