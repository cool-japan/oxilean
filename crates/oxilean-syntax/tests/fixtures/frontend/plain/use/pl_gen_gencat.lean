-- One command declares a category and opens the namespace its quotation parser registers.
macro "both! " a:command b:command : command => `($a:command $b:command)
namespace Foo
scoped syntax "zzq" : term
end Foo
both! declare_syntax_cat foocat open foocat Foo
macro_rules | `(zzq) => `(5)
example : Nat := zzq
