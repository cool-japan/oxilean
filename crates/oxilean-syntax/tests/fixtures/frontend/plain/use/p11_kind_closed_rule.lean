import Lean
import P11Kinds
syntax (name := A.c) "zzroot" : command
namespace N
macro_rules (kind := A.c) | x => `(notation "zzold" => 0)
open A
zzs2
end N
example (zzold : Nat) : Nat := zzold
