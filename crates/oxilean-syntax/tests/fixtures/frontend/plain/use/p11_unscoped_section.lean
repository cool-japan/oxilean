import Lean
namespace N23
open Lean Parser in
@[command_parser] def zzp23 : Parser := node `zzk23 (symbol "zzold23")
end N23
scoped macro (name := zzk23) (priority := high) "zznew23" : command => `(notation "zzt23" => 0)
zzold23
example (zzt23 : Nat) : Nat := zzt23
example (zznew23 : Nat) : Nat := zznew23
