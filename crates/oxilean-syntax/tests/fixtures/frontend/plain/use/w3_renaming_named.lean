syntax (name := Foo.pp) "inRoot" : term
namespace Foo
def other : Nat := 1
end Foo
macro "go " a:command x:ident y:ident z:ident : command => `($a:command  open $x:ident renaming $y → $z)
namespace A
section
go syntax (name := Foo.pp) "inA" : term Foo pp qq
syntax "kk" qq : term
macro_rules | `(kk inA) => `(3)
example : Nat := kk inA
end
end A
