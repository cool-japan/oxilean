import Lean
syntax (name := Foo.quot) "inRoot" : term
macro "go " c:ident x:ident y:ident z:ident : command => `(declare_syntax_cat $c  open $x:ident renaming $y → $z)
namespace A
go Bar Foo quot qq
open Lean in
syntax (name := k2) "kk" qq : term
open Lean in
@[macro k2] def km : Macro := fun _ => `(3)
example : Nat := kk inRoot
end A
