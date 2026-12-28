macro "foo1" : command => `(notation "zzold" => 5)
section
open Nat in open Int in local macro_rules | `(foo1) => `(notation "zznew" => 6)
foo1
end
foo1
example (zznew : Nat) : Nat := zznew
example (zzold : Nat) : Nat := zzold
