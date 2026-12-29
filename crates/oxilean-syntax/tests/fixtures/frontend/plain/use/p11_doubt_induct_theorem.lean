import Lean
section
open Lean Parser
def zzxrg9 : Parser := symbol "zzirg9"
set_option Elab.async false
def Qrg9.zzxrg9.induct : Nat := 1
theorem Qrg9.zzxrg9 : (n : Nat) → 0 + n = n | 0 => rfl | n + 1 => congrArg (· + 1) (Qrg9.zzxrg9 n)
namespace Qrg9
syntax "zzkrg9 " zzxrg9 : term
end Qrg9
end
example (zzkrg9 : Nat) : Nat := zzkrg9
