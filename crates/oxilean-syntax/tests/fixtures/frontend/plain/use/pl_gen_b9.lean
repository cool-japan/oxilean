import Lean
-- W11 S4t (finding B9 of the S4d review, its shape): inside the namespace a deriving registered, an
-- identifier of a macro body resolves against the generated declarations too.
open Lean
structure S where
  x : Nat
deriving Repr
namespace instReprS
syntax (name := zzk) "zzb9" : term
@[macro zzk] def f : Macro := fun s => pure (mkAtomFrom s "1")
end instReprS
#check zzb9
