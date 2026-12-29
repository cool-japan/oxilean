import Lean
section
namespace A0
syntax zzitem := "zzin"
end A0
section
open A0
macro "zzdefb" : command => `(syntax "zzk64" zzitem : term)
end
zzdefb
example (zzk64 : Nat) : Nat := 0
end
