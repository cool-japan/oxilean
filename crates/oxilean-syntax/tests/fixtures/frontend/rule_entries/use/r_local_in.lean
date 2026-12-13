import Lean
open Lean Elab Command

def skipElab : CommandElab := fun _ => pure ()

namespace Foo
scoped syntax "fooTok" : term
end Foo

section
attribute [local command_elab Lean.Parser.Command.namespace] skipElab
namespace Foo
#check fooTok
end
