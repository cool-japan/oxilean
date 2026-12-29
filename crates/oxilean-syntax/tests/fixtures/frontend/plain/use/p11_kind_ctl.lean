import Lean
namespace N
syntax (name := N.X.d) "zzinner" : command
macro (name := X.c) "zzk" : command => `(notation "zzold" => 0)
zzk
end N
example (zzold : Nat) : Nat := zzold
namespace M
scoped macro (name := X.c) "zzs" : command => `(notation "zzolm" => 0)
section
open X
zzs
end
end M
example (zzolm : Nat) : Nat := zzolm
