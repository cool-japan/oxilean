import Lean
syntax (name := Foo.quot) "inRoot" : term
namespace A
declare_syntax_cat Bar in
export Foo (quot)
open Lean in
syntax (name := k2) "kk" quot : term
open Lean in
@[macro k2] def km : Macro := fun _ => `(3)
example : Nat := kk inRoot
end A
