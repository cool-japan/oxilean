module
public import Lean
public meta import Lean
syntax (name := X.c) "zzroot" : command
namespace N
local syntax (name := X.c) "zzk" : command
macro_rules (kind := X.c) | `(command| zzroot) => `(notation "zzold" => 0)
end N
zzroot
example (zzold : Nat) : Nat := zzold
