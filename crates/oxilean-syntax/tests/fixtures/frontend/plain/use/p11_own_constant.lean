import Lean
syntax zzself := "zzin0"
namespace N
macro (name := zzself) "zzm1" : command => `(syntax "zzk1 " zzself : term)
end N
zzm1
example : Nat := zzk1 zzm1
example : Nat := zzk1 zzin0
namespace A
syntax zzitem := "zzina"
macro "zzm2" : command => `(syntax zzitem := "zznew"
  syntax "zzk2 " zzitem : term)
macro "zzm3" : command => `(syntax zzfresh := "zznew3"
  syntax "zzk3 " zzfresh : term)
end A
zzm2
zzm3
example : Nat := zzk2 zzina
example : Nat := zzk2 zznew
example : Nat := zzk3 zznew3
example : Nat := zzk3 zzina
section
macro "zzm4" : command => `(syntax "zzk4 " zzlate : term)
end
syntax zzlate := "zzina4"
zzm4
example (zzk4 : Nat) : Nat := zzk4
def zznot : Nat := 1
macro "zzm5" : command => `(syntax "zzk5 " zznot : term)
namespace B
syntax zznot := "zzinb"
zzm5
end B
example (zzk5 : Nat) : Nat := zzk5
declare_syntax_cat zznot
syntax "zzin6" : zznot
zzm5
example : Nat := zzk5 zzin6
macro "zzm7" : command => `(declare_syntax_cat zzct
  syntax "zzin7" : zzct
  syntax "zzk7 " zzct : term)
zzm7
example (zzk7 : Nat) : Nat := zzk7
