#guard_expr (fun (h : False) => (by grind : Nat)) =~ (fun (h : False) => (by grind : Nat))
#guard_msgs (drop error) in
syntax (name := grind_1) "zz1" : term
example (zz1 : Nat) : Nat := zz1
-- control: a free name of the same shape without an index registers
syntax (name := grind_x) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
