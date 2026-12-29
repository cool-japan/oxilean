module
public import Lean
public meta import Lean
syntax (name := X.c) "zzroot" : command
namespace N
local syntax (name := X.c) "zzk" : command
local macro_rules (kind := X.c) | `(command| zzk) => `(notation "zzold" => 0)
zzk
end N
example (zzold : Nat) : Nat := zzold
