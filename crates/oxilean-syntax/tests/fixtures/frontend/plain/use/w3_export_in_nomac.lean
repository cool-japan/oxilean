import Lean
syntax (name := Foo.quot) "inRoot" : term
namespace A
declare_syntax_cat Foo in
export Foo (quot)
open Lean in
syntax (name := k2) "kk" quot : term
syntax "itm" : Foo
#guard_msgs (drop error) in
example : Nat := kk `(Foo| itm)
end A
