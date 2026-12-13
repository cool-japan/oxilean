import Lean
open Lean Elab Command

def skipElab : CommandElab := fun _ => pure ()

namespace Foo
scoped syntax "fooTok" : term
end Foo

attribute [command_elab Lean.Parser.Command.namespace] skipElab
attribute [-macro] skipElab
namespace Foo
#check_failure fooTok
end Foo
