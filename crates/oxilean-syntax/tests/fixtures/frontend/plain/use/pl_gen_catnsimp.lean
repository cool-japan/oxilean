-- The namespaces `foocat` and `X` of an import.
import PlGenY
namespace Foo
scoped syntax "zzq" : term
end Foo
namespace Goo
scoped syntax "zzr" : term
end Goo
open foocat X Foo
macro_rules | `(zzq) => `(5)
example : Nat := zzq
-- Control: an unknown namespace drops the whole `open`.
#guard_msgs (drop error) in
open Yno Goo
example (zzr : Nat) : Nat := zzr
