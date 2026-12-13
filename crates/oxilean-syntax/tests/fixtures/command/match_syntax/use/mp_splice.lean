syntax (name := pq) "pq " term,* : command
macro_rules
  | `(command| pq $[$xs:num],*) => `(#print "arm1")
  | `(command| pq $x:ident) => `(#print "arm2")
pq 1, 2
pq a
pq
pq a, b
pq 1, a
syntax (name := ps) "ps " term,* : command
macro_rules
  | `(command| ps $x, $ys,*) => `(#print "arm1")
  | `(command| ps $x) => `(#print "arm2")
ps 1, 2, 3
ps 1
ps
ps 1, 2
