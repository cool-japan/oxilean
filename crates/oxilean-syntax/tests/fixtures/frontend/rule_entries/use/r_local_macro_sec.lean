import Lean
open Lean Elab Command

def skipMacro : Macro := fun _ => pure (mkNullNode #[])

namespace Foo
scoped syntax "fooTok" : term
end Foo

section
attribute [local macro Lean.Parser.Command.open] skipMacro
open Foo
#check fooTok
end
