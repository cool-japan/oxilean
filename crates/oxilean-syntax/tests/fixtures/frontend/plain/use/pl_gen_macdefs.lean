-- One command makes a definition and a `syntax` under a name Lean generates below it.
macro "both! " a:command b:command : command => `($a:command $b:command)
#guard_msgs (drop error) in
both! def ff (n : Nat) : Nat := (match n with | 0 => 1 | _ => 2) syntax (name := ff.match_1) "zz1" : term
example (zz1 : Nat) : Nat := zz1
