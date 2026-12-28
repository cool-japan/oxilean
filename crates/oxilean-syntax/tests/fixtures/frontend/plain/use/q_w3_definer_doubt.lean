open Lean
macro "both! " a:command b:command : command => `($a:command $b:command)
macro "foo1" : command => `(notation "zzold" => 5)
macro (name := zzb) "zzcmdb" : command => `(notation "zzmid" => 5)
macro (name := zzc) "zzcmdc" : command => `(notation "zznew" => 6)
syntax (name := zzq) "zzcmdq" : command
namespace ZzE
end ZzE
section
open Nat in both! open ZzE local macro "zzloc" : command => `(notation "zznew" => 6)
zzloc
end
example (zzold : Nat) : Nat := zzold
example (zzmid : Nat) : Nat := zzmid
example (zznew : Nat) : Nat := zznew
