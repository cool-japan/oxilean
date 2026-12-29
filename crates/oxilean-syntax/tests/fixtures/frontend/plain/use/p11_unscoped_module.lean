module
import Lean
open Lean Parser in
@[command_parser] meta def zzpMe : Parser := node `zzkMe (symbol "zzoldMe")
scoped macro (name := zzkMe) "zznewMe" : command => `(notation "zztMe" => 0)
zzoldMe
example (zztMe : Nat) : Nat := zztMe
