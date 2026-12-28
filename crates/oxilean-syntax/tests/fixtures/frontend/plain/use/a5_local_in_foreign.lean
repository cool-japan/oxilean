import Lean
macro "both!" a:command b:command : command => `($a:command $b:command)
both! open Nat in local macro_rules | `(#print $s:str) => `(notation "zznew" => 6) #print "f"
example (zznew : Nat) : Nat := zznew
