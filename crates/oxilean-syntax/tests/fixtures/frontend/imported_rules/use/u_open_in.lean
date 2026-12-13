import ImpR.OpenRule
namespace Foo
scoped syntax "fooTok" : term
end Foo
open Foo in #check_failure fooTok
#check_failure fooTok
