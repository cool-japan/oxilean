-- S4w part 3c (a form that was safe before): the template opens a namespace.
namespace Foo
scoped syntax "zzq" : term
end Foo
macro "both! " a:command b:command : command => `($a:command $b:command)
macro "foo1" : command => `(open Foo)
both! macro_rules | `(foo1) => `(def zzdummy := 1) foo1
example (zzq : Nat) : Nat := zzq
