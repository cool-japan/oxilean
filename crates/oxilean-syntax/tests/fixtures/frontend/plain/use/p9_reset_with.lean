macro "both! " a:command b:command : command => `($a:command $b:command)
macro "foo1" : command => `(notation "zzold" => 5)
syntax (name := zzq) "zzcmdq" : command
namespace ZzN
scoped macro_rules | `(zzcmdq) => `(def zzq1 := 1)
end ZzN
open Nat in both! open ZzN local macro_rules | `(foo1) => `(notation "zznew" => 6)
foo1
example (zzold : Nat) : Nat := zzold
example (zznew : Nat) : Nat := zznew
