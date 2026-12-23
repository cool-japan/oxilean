-- R1b-F1: an element of a block registers no namespace when its last component starts with `_`
-- (`registerNamePrefixes`; `expandNamespacedDeclaration` does not run on an element).
namespace Foo
end Foo
namespace Goo
end Goo
namespace A
mutual
def Foo._bar : Nat := 0
def baz : Nat := 0
end
open Foo
namespace Foo
scoped syntax "zzq" : term
end Foo
example (zzq : Nat) : Nat := zzq
mutual
def Goo.bar : Nat := 0
def baz2 : Nat := 0
end
set_option linter.ambiguousOpen false
open Goo
namespace Goo
scoped syntax "zzr" : term
macro_rules | `(zzr) => `(3)
end Goo
example : Nat := zzr
end A
