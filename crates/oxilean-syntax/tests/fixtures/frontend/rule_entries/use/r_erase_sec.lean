import Lean
open Lean Elab Command

def skipElab : CommandElab := fun _ => pure ()

namespace Foo
scoped syntax "fooTok" : term
end Foo

attribute [command_elab Lean.Parser.Command.namespace] skipElab
section
attribute [-command_elab] skipElab
end
namespace Foo
#check fooTok
