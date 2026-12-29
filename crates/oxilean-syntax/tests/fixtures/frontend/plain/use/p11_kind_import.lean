import Lean
import K6M
namespace N
macro (name := X.c) "zzk" : command => `(notation "zzold" => 0)
zzk
end N
example (zzold : Nat) : Nat := zzold
