-- One command declares a constant it names itself and asks for a reserved name below it.
macro "both! " a:command b:command : command => `($a:command $b:command)
#guard_msgs (drop error) in
both! syntax "foo" : term syntax (name := termFoo.eq_1) "zz1" : term
example (zz1 : Nat) : Nat := zz1
