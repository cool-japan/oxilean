namespace Foo
def quot : Nat := 1
scoped syntax "zzq" : term
end Foo
namespace A
macro "go " c:ident x:ident y:ident : command => `(declare_syntax_cat $c  open $x:ident hiding $y)
go Other Foo quot
macro_rules | `(zzq) => `(5)
example : Nat := zzq
end A
