import Lean
import Q6M
namespace T1
open Lean in
macro (name := zzc1) "zzt1c" : command => `(syntax "zzu1c " : $(mkIdent `term))
open Lean in
macro (name := mkIdent) "zzt1" : command => `(syntax "zzu1 " : $(mkIdent `term))
zzt1c
zzt1
end T1
example (zzu1c : Nat) : Nat := zzu1c
example (zzu1 : Nat) : Nat := zzu1
namespace T2
def f : Nat := mkIdent where mkIdent : Nat := 1
namespace f
open Lean in
macro "zzt2" : command => `(syntax "zzu2 " : $(mkIdent `term))
zzt2
end f
end T2
example (zzu2 : Nat) : Nat := zzu2
namespace T3
def f : Nat := 1 where zzq : Lean.Parser.Parser := Lean.Parser.symbol "zzv3"
namespace f
macro "zzt3" : command => `(syntax "zzu3 " zzq : term)
end f
end T3
zzt3
example (zzu3 : Nat) : Nat := zzu3
namespace T4
def f : Nat := 1 where term : Lean.Parser.Parser := Lean.Parser.symbol "zzv4"
namespace f
macro "zzt4" : command => `(syntax "zzu4 " term : term)
end f
end T4
zzt4
example : Nat := zzu4 0
namespace T9
def f : Nat := 1 where zzq : Lean.Parser.Parser := Lean.Parser.symbol "zzv9"
macro "zzt9" : command => `(syntax "zzu9 " f.zzq : term)
end T9
zzt9
example (zzu9 : Nat) : Nat := zzu9
syntax zzself5 := "zzin5"
namespace T5
local macro (name := zzself5) "zzt5" : command => `(syntax "zzu5 " zzself5 : term)
zzt5
example : Nat := zzu5 zzt5
example : Nat := zzu5 zzin5
end T5
namespace T8
structure S where x : Nat deriving Repr
namespace A
syntax instReprS := "zzin8"
macro "zzt8" : command => `(syntax "zzu8 " instReprS : term)
end A
end T8
zzt8
example : Nat := zzu8 zzin8
example : Nat := zzu8 0
syntax zzself12 := "zzin12"
namespace T12
macro (name := zzself12) "zzt12" : command => `(@[term_parser] def zzd12 : Lean.ParserDescr := zzself12)
end T12
example (zzin12 : Nat) : Nat := zzin12
zzt12
example (zzin12 : Nat) : Nat := zzin12
example : Nat := zzt12
syntax instReprP := "zzin13"
namespace T13
structure P where x : Nat deriving Repr
end T13
section
open T13
macro "zzt13" : command => `(syntax "zzu13 " instReprP : term)
end
zzt13
example : Nat := zzu13 zzin13
example : Nat := zzu13 0
macro "zzx20 " a:attr : command => `(@[$a] syntax "zzold20" : term)
zzx20 inherit_doc
example (zzold20 : Nat) : Nat := zzold20
macro (name := Nat.succ) "zzB21 " t:term : command => `(notation "zzold21" => $t)
example (zzold21 : Nat) : Nat := zzold21
syntax (name := zzdup) "zzA22 " term : command
macro (name := zzdup) "zzB22 " t:term : command => `(notation "zzold22" => $t)
zzA22 1
example (zzold22 : Nat) : Nat := zzold22
macro (name := Lean.Parser.Command.check) "zzB23 " t:term : command => `(notation "zzold23" => $t)
#check 1
example (zzold23 : Nat) : Nat := zzold23
zzm61
example (zzk61 : Nat) : Nat := zzk61
