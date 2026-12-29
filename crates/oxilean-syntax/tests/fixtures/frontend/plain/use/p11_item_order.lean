import Lean
namespace A
syntax zzitem := "zzina"
end A
namespace B
syntax zzitem := "zzinb"
end B
open A B in
macro "zzm1" : command => `(syntax "zzk1 " zzitem : term)
open B A in
macro "zzm2" : command => `(syntax "zzk2 " zzitem : term)
section
open B
open A
macro "zzm3" : command => `(syntax "zzk3 " zzitem : term)
end
open A (zzitem) in
open B in
macro "zzm4" : command => `(syntax "zzk4 " zzitem : term)
namespace C
export B (zzitem)
open A in
macro "zzm5" : command => `(syntax "zzk5 " zzitem : term)
end C
open C A in
macro "zzm6" : command => `(syntax "zzk6 " zzitem : term)
open A renaming zzitem → zzren in
macro "zzm7" : command => `(syntax "zzk7 " zzren : term)
open A hiding zzitem in
open B in
macro "zzm8" : command => `(syntax "zzk8 " zzitem : term)
export A (zzitem)
open B in
macro "zzm9" : command => `(syntax "zzk9 " zzitem : term)
namespace D
syntax zzitem := "zzind"
zzm1
zzm2
zzm3
zzm4
zzm5
zzm6
zzm7
zzm8
zzm9
end D
example : Nat := zzk1 zzina
example : Nat := zzk1 zzinb
example : Nat := zzk2 zzina
example : Nat := zzk2 zzinb
example : Nat := zzk3 zzina
example : Nat := zzk3 zzinb
example : Nat := zzk4 zzina
example : Nat := zzk4 zzinb
example : Nat := zzk5 zzina
example : Nat := zzk5 zzinb
example : Nat := zzk6 zzina
example : Nat := zzk6 zzinb
example : Nat := zzk7 zzina
example : Nat := zzk7 zzinb
example : Nat := zzk8 zzina
example : Nat := zzk8 zzinb
example : Nat := zzk9 zzina
example : Nat := zzk9 zzinb
