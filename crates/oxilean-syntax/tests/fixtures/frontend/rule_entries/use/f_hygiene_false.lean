import Lean
open Lean Elab Command

set_option hygiene false in
macro "mk_ns_unhyg" : command => `(namespace Foo)

macro "mk_ns_hyg" : command => `(namespace Bar)

namespace Foo
scoped syntax "fooTok" : term
end Foo

mk_ns_unhyg
#check_failure fooTok
end Foo

mk_ns_hyg
#check_failure fooTok
