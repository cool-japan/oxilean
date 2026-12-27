import Lean
-- free control of G2-3: a generated constant in the LAST part of a command (nothing follows it)
namespace Foo
scoped syntax "zzq" : term
end Foo
open Foo in
syntax "kk" term : term
set_option hygiene false in
notation "kn" => 3
namespace A.B
end A.B
#guard_msgs (drop error) in
example : Nat := kk 1
example : Nat := kn
example (zzq : Nat) : Nat := zzq
