import Lean
import K5M
syntax (name := A.X.c) "zzroot" : command
namespace N
open A in
macro_rules (kind := A.X.c) | `(command| zzs) => `(notation "zzold" => 0)
open A in
zzs
end N
example (zzold : Nat) : Nat := zzold
