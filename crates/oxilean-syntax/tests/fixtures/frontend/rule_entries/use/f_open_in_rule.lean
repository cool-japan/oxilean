import Lean
namespace Foo
scoped syntax "fooTok" : term
end Foo
macro_rules | `(open $_x:ident) => `(section)
open Foo in #check_failure fooTok
#check_failure fooTok
