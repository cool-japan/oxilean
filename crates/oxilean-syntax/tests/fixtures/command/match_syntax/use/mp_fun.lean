open Lean
syntax (name := pzK) "pz " term : command
def fz : Macro := fun
  | `(command| pz $x:num) => `(#print "arm1")
  | `(command| pz $x:ident) => `(#print "arm2")
  | _ => Macro.throwUnsupported
attribute [macro pzK] fz
pz 1
pz a
pz "s"
syntax (name := pyK) "py" num* : command
def fy : Macro := fun
  | `(command| py $x $y) => `(#print "arm1")
  | `(command| py $x $ys*) => `(#print "arm2")
  | `(command| py $xs*) => `(#print "arm3")
  | _ => Macro.throwUnsupported
attribute [macro pyK] fy
py
py 1
py 1 2
py 1 2 3
