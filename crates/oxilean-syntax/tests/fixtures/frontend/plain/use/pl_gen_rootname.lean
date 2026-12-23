-- `syntax (name := _root_.X.y)` inside a namespace declares `X.y` and the namespace `X`.
namespace Foo
scoped syntax "zzq" : term
end Foo
namespace Goo
scoped syntax "zzr" : term
end Goo
namespace A
syntax (name := _root_.X.y) "zza" : term
end A
open X Foo
macro_rules | `(zzq) => `(5)
example : Nat := zzq
-- Control: an unknown namespace drops the whole `open`.
#guard_msgs (drop error) in
open Yno Goo
example (zzr : Nat) : Nat := zzr
