import Lean
syntax (name := X.c) "zzroot" : command
namespace N
local syntax (name := X.c) "zzk" : command
macro_rules (kind := X.c) | _ => `(notation "zzold" => 0)
zzk
end N
example (zzold : Nat) : Nat := zzold
