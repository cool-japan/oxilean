syntax (name := Foo.pp) "inRoot" : term
namespace Foo
def other : Nat := 1
end Foo
macro "go " a:command x:ident y:ident : command => `($a:command  export $x:ident ($y))
namespace A
section
go syntax (name := Foo.pp) "inA" : term Foo pp
syntax "kk" pp : term
macro_rules | `(kk inA) => `(3)
example : Nat := kk inA
end
end A
