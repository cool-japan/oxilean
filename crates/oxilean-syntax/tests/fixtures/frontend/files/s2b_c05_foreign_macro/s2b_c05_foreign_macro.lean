import Lean
syntax "zz0" : term
macro_rules | `(zz0) => `(0)
def z0 := zz0
macro_rules | `(#print $x:ident) => `(notation "zz1" => 1)
def beforePrint := 1
#print Nat
def z1 := zz1
