syntax (name := pu) "pu" num* : command
macro_rules
  | `(command| pu $x $y) => `(#print "arm1")
  | `(command| pu $x $ys*) => `(#print "arm2")
  | `(command| pu $z $zs*) => `(#print "arm3")
pu
pu 1
pu 1 2
pu 1 2 3
