syntax (name := pc) "pc" (" !")? term : command
macro_rules
  | `(command| pc ! $x:num) => `(#print "arm1")
  | `(command| pc $[!]? $x:ident) => `(#print "arm2")
  | `(command| pc $x) => `(#print "arm3")
pc ! 3
pc ! a
pc a
pc 3
pc ! "s"
syntax phArg := "[" num "]"
syntax (name := ph) "ph" (phArg)? term : command
macro_rules
  | `(command| ph $(b?)? $x:ident) => `(#print "arm1")
  | `(command| ph $x:num) => `(#print "arm2")
pc 1
ph [1] a
ph a
ph [1] 2
ph 2
