syntax (name := pf) "pf" num* : command
macro_rules
  | `(command| pf $x $y) => `(#print "arm1")
  | `(command| pf $x $ys*) => `(#print "arm2")
  | `(command| pf $xs*) => `(#print "arm3")
pf
pf 1
pf 1 2
pf 1 2 3
syntax (name := pg) "pg" num* : command
macro_rules
  | `(command| pg $x $ys* $z) => `(#print "arm1")
  | `(command| pg $x) => `(#print "arm2")
pg
pg 1
pg 1 2
pg 1 2 3
