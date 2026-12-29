import Lean
import P11Kinds
namespace N
macro (name := X.c) "zzk" : command => `(notation "zzold" => 0)
zzk
end N
example (zzold : Nat) : Nat := zzold
