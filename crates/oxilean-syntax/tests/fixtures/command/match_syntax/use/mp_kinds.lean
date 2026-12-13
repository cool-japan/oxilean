syntax (name := pa) "pa " term : command
macro_rules
  | `(command| pa foo) => `(#print "arm1")
  | `(command| pa 5) => `(#print "arm2")
  | `(command| pa $x:ident) => `(#print "arm3")
  | `(command| pa $x:num) => `(#print "arm4")
  | `(command| pa ($x)) => `(#print "arm5")
  | `(command| pa $x:str) => `(#print "arm6")
pa foo
pa bar
pa 5
pa 7
pa (1 + 2)
pa "s"
pa 1 + 2
pa fun x => x
