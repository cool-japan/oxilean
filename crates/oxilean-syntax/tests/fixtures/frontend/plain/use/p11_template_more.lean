import Lean
-- the name a template declares is another name than the same letters by hand
macro "zzmc" : command => `(def zzp : Nat := 1)
zzmc
def zzp : @Lean.Parser.Parser := leading_parser "zzin1"
syntax "zzkc " zzp : term
example (zzkc : Nat) : Nat := 0
-- a type of a template
section
open Lean Parser
macro "zzmd " n:ident : command => `(def $n : Parser := leading_parser "zzin2")
end
zzmd zzq
syntax "zzkd " zzq : term
example (zzkd : Nat) : Nat := 0
-- a number of a template: 60 where the macro stands, 70 at the use
namespace A
def zzn : Nat := 60
macro "zzmf " n:ident : command => `(def $n : Nat := zzn)
end A
def zzn : Nat := 70
zzmf zzv
@[term_parser] def zzp3 : Lean.Parser.Parser := leading_parser:zzv "zzkf"
example : Nat := 1 + zzkf
-- parser names of a template: a category, an alias, a parser of the macro's place
section
open Lean Parser
macro "zzmj" : command => `(syntax "zzkj " term : term)
macro "zzmk" : command => `(syntax "zzkk " ident : term)
end
zzmj
example (zzkj : Nat) : Nat := 0
zzmk
example (zzkk : Nat) : Nat := 0
namespace A
syntax zzitem := "zzin"
macro "zzml" : command => `(macro "zzkl " zzitem : command => `(def zzd := 1))
end A
zzml
example (zzkl : Nat) : Nat := 0
-- the rule of a kind X.antiquot is written for X
macro (name := Lean.Parser.Command.section.antiquot) "zzx" "zzy" "zzz" : command => `(notation "zzn4" => 0)
zzx zzy zzz
section
example (zzn4 : Nat) : Nat := 0
