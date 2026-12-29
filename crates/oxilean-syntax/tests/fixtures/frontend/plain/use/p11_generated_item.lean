import Lean
namespace N6
syntax instReprS := "zzin6"
namespace A
structure S where
  x : Nat
  deriving Repr
macro "zzm61" : command => `(syntax "zzk61 " instReprS : term)
end A
end N6
zzm61
example (zzk61 : Nat) : Nat := zzk61
