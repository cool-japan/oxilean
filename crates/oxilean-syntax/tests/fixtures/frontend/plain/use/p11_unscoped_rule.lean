import Lean
open Lean Parser in
@[command_parser] def zzpA : Parser := node `zzkA (symbol "zzoldA")
scoped macro (name := zzkA) "zznewA" : command => `(notation "zztA" => 0)
zzoldA
example (zztA : Nat) : Nat := zztA
