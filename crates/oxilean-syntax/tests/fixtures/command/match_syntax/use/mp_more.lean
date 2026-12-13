syntax pmArg := "[" num "]"
syntax (name := pm) "pm" (pmArg)? ident* : command
macro_rules
  | `(command| pm $[[$n]]? $x) => `(#print "arm1")
  | `(command| pm [%$tk $n] $x $y) => `(#print "arm2")
pm [1] a
pm a
pm [1] a b
pm a b
pm [1]
syntax (name := pn) "pn " term : command
macro_rules
  | `(command| pn $x:term) => `(#print "arm1")
pn 1
pn a
