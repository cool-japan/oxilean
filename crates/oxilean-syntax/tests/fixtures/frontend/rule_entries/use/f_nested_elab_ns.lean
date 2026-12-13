import Lean
open Lean Elab Command

namespace Foo
scoped syntax "zzz_scoped" : term
end Foo

@[command_elab Lean.Parser.Command.namespace] def myNs : CommandElab := fun _ => pure ()

macro "mk_ns " x:ident : command => `(namespace $x)

mk_ns Foo

#check_failure zzz_scoped
