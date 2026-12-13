import Lean
open Lean Elab Command

def skipElab : CommandElab := fun _ => pure ()
def skipMacro : Macro := fun stx => pure (mkNullNode #[])

namespace Foo
scoped syntax "fooTok" : term
end Foo

section
attribute [local command_elab Lean.Parser.Command.namespace] skipElab
attribute [local macro Lean.Parser.Command.open] skipMacro
end

namespace Foo
#check fooTok
end Foo
open Foo
#check fooTok
