import Lean
open Lean Elab Command
macro "both! " a:command b:command : command => `($a:command $b:command)
macro "foo1" : command => `(notation "zzold" => 5)
syntax (name := zzq) "zzcmdq" : command
namespace ZzL
scoped elab_rules : command | `(zzcmdq) => pure ()
end ZzL
open Nat in both! open ZzL local macro_rules | `(foo1) => `(notation "zznew" => 6)
foo1
example (zzold : Nat) : Nat := zzold
example (zznew : Nat) : Nat := zznew
