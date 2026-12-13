syntax (name := pd) "pd " term : command
macro_rules
  | `(command| pd $x) => `(#print "arm1")
  | `(command| pd $y) => `(#print "arm2")
pd 1
syntax (name := pe) "pe " term : command
macro_rules
  | `(command| pe $x:num) => `(#print "arm1")
  | `(command| pe 5) => `(#print "arm2")
pe 5
pe a
