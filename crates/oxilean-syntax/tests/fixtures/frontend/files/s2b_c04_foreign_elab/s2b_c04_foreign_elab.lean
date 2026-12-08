import Lean
open Lean Elab Command
syntax (name := cmdA) "#cmdA" : command
@[command_elab cmdA] def elabA : CommandElab := fun _ => pure ()
namespace NsA
syntax (name := cmdN) "#cmdN" : command
end NsA
namespace NsA.Inner
@[command_elab cmdN] def elabN : CommandElab := fun _ => pure ()
end NsA.Inner
def afterAttr := 1
#check afterAttr
notation "nnA" => 2
def useA := nnA
@[command_elab check] def elabCheck : CommandElab := fun _ => pure ()
def stillKnown := 2
#check stillKnown
notation "nnB" => 3
def useB := nnB
