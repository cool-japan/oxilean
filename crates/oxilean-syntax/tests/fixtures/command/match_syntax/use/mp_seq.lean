syntax (name := pb) "pb " term,* : command
macro_rules
  | `(command| pb) => `(#print "arm1")
  | `(command| pb $x:ident) => `(#print "arm2")
  | `(command| pb $[$xs:num],*) => `(#print "arm3")
  | `(command| pb $x, $y, $z) => `(#print "arm4")
  | `(command| pb $xs,*) => `(#print "arm5")
pb
pb a
pb 1
pb 1, 2
pb 1, a
pb a, b
pb a, b, c
pb a, b, c, d
