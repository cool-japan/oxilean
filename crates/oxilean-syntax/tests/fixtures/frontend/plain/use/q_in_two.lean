open Lean
macro "both! " a:command b:command : command => `($a:command $b:command)
macro "foo1" : command => `(notation "zzold" => 5)
macro (name := zzb) "zzcmdb" : command => `(notation "zzmid" => 5)
macro (name := zzc) "zzcmdc" : command => `(notation "zznew" => 6)
syntax (name := zzq) "zzcmdq" : command
section
open Nat in set_option pp.all true in local macro_rules | `(foo1) => `(notation "zznew" => 6)
foo1
end
foo1
example (zzold : Nat) : Nat := zzold
example (zzmid : Nat) : Nat := zzmid
example (zznew : Nat) : Nat := zznew
