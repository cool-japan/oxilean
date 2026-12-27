import Lean
syntax (name := Foo.quot) "inRoot" : term
macro "go " c:ident x:ident y:ident : command => `(declare_syntax_cat $c  export $x:ident ($y))
namespace A
go Bar Foo quot
open Lean in
syntax (name := k2) "kk" quot : term
open Lean in
@[macro k2] def km : Macro := fun _ => `(3)
example : Nat := kk inRoot
end A
