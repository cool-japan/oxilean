import Lean
namespace A
syntax zzp := "zzina"
end A
namespace B
syntax zzp := "zzinb"
export A (zzp)
end B
open A in
macro "zzm1" : command => `(syntax "zzk1 " zzp : term)
zzm1
example : Nat := zzk1 zzina
section
open A
macro "zzm2" : command => `(syntax "zzk2 " zzp : term)
end
open B (zzp)
zzm2
example : Nat := zzk2 zzina
example : Nat := zzk2 zzinb
namespace A
private syntax zzpr := "zzinpr"
macro "zzm3" : command => `(syntax "zzk3 " zzpr : term)
end A
syntax zzpr := "zzinro"
zzm3
example : Nat := zzk3 zzinpr
example : Nat := zzk3 zzinro
namespace C.D
syntax zzr := "zzinr"
end C.D
namespace C
macro "zzm4" : command => `(syntax "zzk4 " D.zzr : term)
end C
namespace D
syntax zzr := "zzinx"
end D
zzm4
example : Nat := zzk4 zzinr
example : Nat := zzk4 zzinx
