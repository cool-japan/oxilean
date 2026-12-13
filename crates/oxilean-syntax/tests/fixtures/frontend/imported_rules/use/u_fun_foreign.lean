import Lean
open Lean
def prC : Macro := fun
  | `(#print "f") => `(notation "zzq4" => (4 : Nat))
  | _ => Macro.throwUnsupported
attribute [macro Lean.Parser.Command.print] prC
attribute [-macro] prC
#print "f"
#check zzq4
def nsMac : Macro := fun
  | `(namespace Foo) => `(notation "zzq1" => (1 : Nat))
  | _ => Macro.throwUnsupported
attribute [macro Lean.Parser.Command.namespace] nsMac
namespace Foo
#check zzq1
namespace Baz
def y := 2
end Baz
#check Baz.y
def prA : Macro := fun
  | `(#print $_s:str) => `(notation "zzq2" => (2 : Nat))
  | _ => Macro.throwUnsupported
def prB : Macro := fun
  | `(#print "b") => `(notation "zzq3" => (3 : Nat))
  | _ => Macro.throwUnsupported
section
attribute [local macro Lean.Parser.Command.print] prA
attribute [local macro Lean.Parser.Command.print] prB
#print "b"
#check zzq3
#print "c"
#check zzq2
end
#print "d"
#print Nat
