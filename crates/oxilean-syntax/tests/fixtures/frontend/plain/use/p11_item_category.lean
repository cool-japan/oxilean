import Lean
namespace A
syntax zzitem := "zzina"
macro "zzm1" : command => `(syntax "zzk1 " zzitem : term)
macro "zzm2" : command => `(syntax "zzk2 " zzitem:60 : term)
macro "zzm3" : command => `(syntax zzitem " zzk3" : zzitem)
macro "zzm4" : command => `(syntax "zzk4 " zzitem : zzitem)
end A
declare_syntax_cat zzitem
syntax "zzcat" : zzitem
syntax "zzuse " zzitem : term
open A in
macro "zzm5" : command => `(syntax "zzk5 " zzitem : term)
macro "zzm6" : command => `(syntax "zzk6 " zzitem : term)
zzm1
zzm2
zzm3
zzm4
zzm5
namespace A
zzm6
end A
example : Nat := zzk1 zzina
example : Nat := zzk1 zzcat
example (zzk2 : Nat) : Nat := zzk2
example : Nat := zzuse zzcat zzk3
example : Nat := zzuse zzk4 zzina
example : Nat := zzuse zzk4 zzcat
example : Nat := zzk5 zzina
example : Nat := zzk5 zzcat
example : Nat := zzk6 zzina
example : Nat := zzk6 zzcat
section
open Lean.Parser.Tactic.Conv in
macro "zzn1" : command => `(syntax "zzl1 " conv : term)
zzn1
example : Nat := zzl1 rfl
example : Nat := zzl1 conv => skip
open Lean.Parser Lean.Parser.Term in
macro "zzn2" : command => `(syntax "zzl2 " ident "zzle" : term)
zzn2
example : Nat := zzl2 a zzle
example : Nat := zzl2 1 zzle
end
