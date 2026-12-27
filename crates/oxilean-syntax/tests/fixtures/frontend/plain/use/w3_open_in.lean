import Lean
syntax (name := Foo.quot) "inRoot" : term
namespace A
declare_syntax_cat Foo in
open Foo in
syntax (name := k2) "kk" quot : term
open Lean in
@[macro k2] def km : Macro := fun _ => `(3)
syntax "itm" : Foo
example : Nat := kk `(Foo| itm)
end A
