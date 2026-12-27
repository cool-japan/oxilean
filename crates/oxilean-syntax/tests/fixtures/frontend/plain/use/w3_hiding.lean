namespace Foo
def quot : Nat := 1
scoped syntax "zzq" : term
end Foo
namespace A
macro "go " c:ident x:ident y:ident : command => `(declare_syntax_cat $c  open $x:ident hiding $y)
go Foo Foo quot
example (zzq : Nat) : Nat := zzq
end A
