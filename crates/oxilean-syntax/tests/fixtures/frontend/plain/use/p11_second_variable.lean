import Lean
syntax zzst7 := "zzinat7"
macro "zzmat7" : command => `(syntax "zzkat7 " zzst7 : term)
section
variable (zzst7 : Nat)
zzmat7
end
example (zzkat7 : Nat) : Nat := zzkat7
