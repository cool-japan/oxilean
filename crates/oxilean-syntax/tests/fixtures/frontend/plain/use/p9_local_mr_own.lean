-- a local macro_rules of a kind of the file behind `in`
macro "foo1" : command => `(notation "zzold" => 5)
open Nat in local macro_rules | `(foo1) => `(notation "zznew" => 6)
foo1
example (zzold : Nat) : Nat := zzold
example (zznew : Nat) : Nat := zznew
