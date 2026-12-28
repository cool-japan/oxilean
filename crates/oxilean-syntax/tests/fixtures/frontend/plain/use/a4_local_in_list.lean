import Lean
macro "both!" a:command b:command : command => `($a:command $b:command)
macro "foo1" : command => `(notation "zzold" => 5)
both! open Nat in local macro_rules | `(foo1) => `(notation "zznew" => 6) foo1
example (zzold : Nat) : Nat := zzold
example (zznew : Nat) : Nat := zznew
