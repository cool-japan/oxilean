import Lean
open Lean.Parser in
@[command_parser] def X.c := leading_parser "zzroot"
namespace N
open Lean.Parser in
@[command_parser] private def X.c := leading_parser "zzk"
macro_rules (kind := X.c) | `(command| zzk) => `(notation "zzold" => 0)
zzk
end N
example (zzold : Nat) : Nat := zzold
