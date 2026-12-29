import Lean
namespace N
local syntax (name := N.X.c) "zzinner" : command
macro (name := X.c) "zzk" : command => `(notation "zzold" => 0)
zzk
end N
example (zzold : Nat) : Nat := zzold
