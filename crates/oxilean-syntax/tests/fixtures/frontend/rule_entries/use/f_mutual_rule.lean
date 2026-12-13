import Lean
open Lean Elab Command
namespace Foo
scoped syntax "fooTok" : term
end Foo
def skipElab : CommandElab := fun _ => pure ()
attribute [command_elab Lean.Parser.Command.open] skipElab
mutual
open Foo
def mutA : Nat → Nat
  | 0 => 0
  | n+1 => mutB n
def mutB : Nat → Nat
  | 0 => 1
  | n+1 => mutA n
end
#check_failure fooTok
