import Lean
syntax (name := Foo.quot) "inRoot" : term
macro "go " c:ident x:ident y:ident z:ident : command => `(declare_syntax_cat $c  open $x:ident renaming $y → $z)
namespace A
go Foo Foo quot qq
open Lean in
syntax (name := k2) "kk" qq : term
syntax "itm" : Foo
#guard_msgs (drop error) in
example : Nat := kk `(Foo| itm)
end A
