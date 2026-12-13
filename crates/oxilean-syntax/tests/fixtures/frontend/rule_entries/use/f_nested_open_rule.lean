import Lean
namespace Foo
scoped syntax "fooTok" : term
end Foo
macro "myopen" : command => `(open Foo)
section
myopen
#check_failure fooTok
end
macro_rules | `(open $_x:ident) => `(section)
myopen
#check_failure fooTok
