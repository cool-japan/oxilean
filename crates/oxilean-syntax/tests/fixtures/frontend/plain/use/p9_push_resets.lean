macro "both4! " a:command b:command c:command d:command : command => `($a:command $b:command $c:command $d:command)
macro "foo1" : command => `(notation "zzold" => 5)
open Nat in both4! section local macro_rules | `(foo1) => `(notation "zznew" => 6) end foo1
example (zzold : Nat) : Nat := zzold
example (zznew : Nat) : Nat := zznew
