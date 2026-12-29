import Lean
section
open Lean Parser
def zzxrg10 : Parser := symbol "zzirg10"
def Qrg10.zzxrg10.induct : Nat := 1
partial def Qrg10.zzxrg10 : Nat → Nat | 0 => 0 | n+1 => Qrg10.zzxrg10 n
namespace Qrg10
syntax "zzkrg10 " zzxrg10 : term
end Qrg10
end
example (zzkrg10 : Nat) : Nat := zzkrg10
