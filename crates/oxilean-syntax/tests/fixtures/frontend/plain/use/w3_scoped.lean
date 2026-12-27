namespace Foo
def quot : Nat := 1
scoped syntax "zzq" : term
end Foo
namespace A
macro "go " c:ident x:ident : command => `(declare_syntax_cat $c  open scoped $x:ident)
go Foo Foo
example (zzq : Nat) : Nat := zzq
end A
