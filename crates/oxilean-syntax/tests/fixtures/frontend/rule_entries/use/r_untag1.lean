import Lean
open Lean Elab Command

def skipElab : CommandElab := fun _ => pure ()
def other : CommandElab := fun _ => pure ()

namespace Foo
scoped syntax "fooTok" : term
end Foo

attribute [command_elab Lean.Parser.Command.namespace] skipElab
attribute [-command_elab] other skipElab
namespace Foo
#check fooTok
end Foo
