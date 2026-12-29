import Lean
open Lean Parser in
@[command_parser] def zzp22 : Parser := node `zzk22 (symbol "zzold22" >> optional (symbol "zzopt22"))
scoped macro (name := zzk22) "zznew22" : command => `(syntax "zzt22" : term)
zzold22
example (zzt22 : Nat) : Nat := zzt22
