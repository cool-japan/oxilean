import Lean
namespace ZzN
scoped macro "foo1" : command => `(notation "zzold" => 5)
macro "mk1" : command => `(foo1)
end ZzN
mk1
example (zzold : Nat) : Nat := zzold
