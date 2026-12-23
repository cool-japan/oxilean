-- W11 S4v, sixth run (finding F1, the second instance of probe R1, case A): `M.S` is refused
-- by Lean (a field written twice) and held by the port; `attribute [ext] S` inside `M`
-- resolves in Lean through `open N1 (S)` and declares `N1.S.ext`. The control first.
namespace N4
structure S4 where
  x : Nat
end N4
syntax (name := N4.S4.ext) "zzC0" : term
#check (zzC0)
namespace N1
structure S where
  x : Nat
end N1
namespace M
structure S where
  x : Nat
  x : Nat
open N1 (S)
attribute [ext] S
end M
syntax (name := N1.S.ext) "zzA1" : term
#check (zzA1)
