import Lean
macro "both!" a:command b:command : command => `($a:command $b:command)
namespace ZzN
scoped macro "foo1" : command => `(notation "zzold" => 5)
both! end ZzN foo1
example (zzold : Nat) : Nat := zzold
