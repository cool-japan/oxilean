-- The name under `_root_` read by a later part of the same command.
macro "both! " a:command b:command : command => `($a:command $b:command)
namespace Foo
scoped syntax "zzq" : term
end Foo
namespace A
both! syntax (name := _root_.X.y) "zza" : term open X Foo
macro_rules | `(zzq) => `(5)
example : Nat := zzq
end A
