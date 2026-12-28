-- a local macro_rules of a toolchain kind behind `in`
open Nat in local macro_rules | `(#print $_s:str) => `(notation "zznew" => 6)
#print "f"
example (zznew : Nat) : Nat := zznew
