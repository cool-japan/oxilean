import Lean
open Lean
def opM : Macro := fun
  | `(open Foo) => `(notation "zzr5" => (5 : Nat))
  | _ => Macro.throwUnsupported
attribute [local macro Lean.Parser.Command.open] opM in open Foo
#check zzr5
open Foo
