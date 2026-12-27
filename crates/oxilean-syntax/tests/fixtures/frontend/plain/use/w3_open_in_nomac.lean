import Lean
syntax (name := Foo.quot) "inRoot" : term
namespace A
declare_syntax_cat Foo in
open Foo in
syntax (name := k2) "kk" quot : term
syntax "itm" : Foo
#guard_msgs (drop error) in
example : Nat := kk `(Foo| itm)
end A
