-- `declare_syntax_cat foocat` declares `foocat.quot`, so `foocat` is a namespace.
namespace Foo
scoped syntax "zzq" : term
end Foo
namespace Goo
scoped syntax "zzr" : term
end Goo
declare_syntax_cat foocat
open foocat Foo
macro_rules | `(zzq) => `(5)
example : Nat := zzq
-- Control: an unknown namespace drops the whole `open`.
#guard_msgs (drop error) in
open Yno Goo
example (zzr : Nat) : Nat := zzr
