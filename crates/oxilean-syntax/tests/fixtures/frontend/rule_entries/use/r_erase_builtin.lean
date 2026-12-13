import Lean

namespace Foo
scoped syntax "fooTok" : term
end Foo

attribute [-command_elab] Lean.Elab.Command.elabNamespace
namespace Foo
#check fooTok
