import Lean
namespace A
syntax zzp := "zzina"
namespace A
syntax zzp := "zzinaa"
end A
end A
namespace B
open A
macro "zzm1" : command => `(syntax "zzk1 " zzp : term)
end B
zzm1
namespace C
export A.A (zzp)
macro "zzm2" : command => `(syntax "zzk2 " zzp : term)
macro (priority := high) "zzm3" : command => `(scoped syntax (name := zzn) (priority := low) "zzk3 " zzp:max : term)
zzm3
example : Nat := zzk3 zzinaa
end C
zzm2
example : Nat := zzk1 zzina
example : Nat := zzk1 zzinaa
example : Nat := zzk2 zzinaa
example : Nat := zzk2 zzina
example (zzk3 : Nat) : Nat := zzk3
open C in
example (zzk3 : Nat) : Nat := zzk3
