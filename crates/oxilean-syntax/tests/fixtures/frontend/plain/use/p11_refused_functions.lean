import Lean
section
open Lean Parser
def zzxrg1 : Parser := symbol "zzirg1"
def Qrg1.zzxrg1.zzp.eq_1 : Nat := 1
def Qrg1.zzxrg1 : Nat := let rec zzp : Nat := 1; zzp
namespace Qrg1
syntax "zzkrg1 " zzxrg1 : term
end Qrg1
end
example (zzkrg1 : Nat) : Nat := zzkrg1
section
open Lean Parser
def zzxrg2 : Parser := symbol "zzirg2"
def Qrg2.zzxrg2.zzp.eq_1 : Nat := 1
def Qrg2.zzxrg2 : Nat := zzp where zzp : Nat := 1
namespace Qrg2
syntax "zzkrg2 " zzxrg2 : term
end Qrg2
end
example (zzkrg2 : Nat) : Nat := zzkrg2
section
open Lean Parser
def zzxrg3 : Parser := symbol "zzirg3"
def Qrg3.zzxrg3.zzp.zzq.eq_def : Nat := 1
def Qrg3.zzxrg3 : Nat := let rec zzp : Nat := (let rec zzq : Nat := 1; zzq); zzp
namespace Qrg3
syntax "zzkrg3 " zzxrg3 : term
end Qrg3
end
example (zzkrg3 : Nat) : Nat := zzkrg3
section
open Lean Parser
def zzxrg4 : Parser := symbol "zzirg4"
def Qrg4.zzxrg4.eq_1 : Nat := 1
mutual
theorem Qrg4.zzxrg4 : True := trivial
theorem Qrg4.zzy : True := trivial
end
namespace Qrg4
syntax "zzkrg4 " zzxrg4 : term
end Qrg4
end
example (zzkrg4 : Nat) : Nat := zzkrg4
section
open Lean Parser
def zzxrg5 : Parser := symbol "zzirg5"
def Qrg5.zzxrg5.induct : Nat := 1
def Qrg5.zzxrg5 : Nat → Nat | 0 => 0 | n+1 => Qrg5.zzxrg5 n
namespace Qrg5
syntax "zzkrg5 " zzxrg5 : term
end Qrg5
end
example (zzkrg5 : Nat) : Nat := zzkrg5
section
open Lean Parser
def zzxrg6 : Parser := symbol "zzirg6"
def Qrg6.zzxrg6.mutual_induct : Nat := 1
def Qrg6.zzxrg6 : Nat → Nat | 0 => 0 | n+1 => Qrg6.zzxrg6 n
namespace Qrg6
syntax "zzkrg6 " zzxrg6 : term
end Qrg6
end
example (zzkrg6 : Nat) : Nat := zzkrg6
section
open Lean Parser
def zzxrg7 : Parser := symbol "zzirg7"
def Qrg7.zzy.induct : Nat := 1
mutual
def Qrg7.zzxrg7 : Nat → Nat | 0 => 0 | n+1 => Qrg7.zzy n
def Qrg7.zzy : Nat → Nat | 0 => 0 | n+1 => Qrg7.zzxrg7 n
end
namespace Qrg7
syntax "zzkrg7 " zzxrg7 : term
end Qrg7
end
example (zzkrg7 : Nat) : Nat := zzkrg7
section
open Lean Parser
def zzxrg8 : Parser := symbol "zzirg8"
def Qrg8.zzxrg8.zzp.induct : Nat := 1
def Qrg8.zzxrg8 : Nat → Nat := zzp where zzp : Nat → Nat | 0 => 0 | n+1 => zzp n
namespace Qrg8
syntax "zzkrg8 " zzxrg8 : term
end Qrg8
end
example (zzkrg8 : Nat) : Nat := zzkrg8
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
section
open Lean Parser
def zzxrg11 : Parser := symbol "zzirg11"
def Qrg11.zzxrg11.induct : Nat := 1
def Qrg11.zzxrg11.mutual_induct : Nat := 1
def Qrg11.zzxrg11 : Nat := 1
namespace Qrg11
syntax "zzkrg11 " zzxrg11 : term
end Qrg11
end
example (zzkrg11 : Nat) : Nat := zzkrg11
