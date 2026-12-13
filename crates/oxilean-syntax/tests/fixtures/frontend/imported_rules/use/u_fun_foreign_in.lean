import Lean
open Lean
def prC : Macro := fun
  | `(#print "f") => `(notation "zzr4" => (4 : Nat))
  | _ => Macro.throwUnsupported
attribute [macro Lean.Parser.Command.print] prC
attribute [-macro] prC in #print "f"
#check zzr4
#print "f"
#check zzr4
