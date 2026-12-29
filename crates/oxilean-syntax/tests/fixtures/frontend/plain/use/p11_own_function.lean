import Lean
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
