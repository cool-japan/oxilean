#discr_tree_simp_key (Nat.succ (unsafe (3 : Nat)) = 2)
#guard_msgs (drop error) in
syntax (name := unsafe_1) "zz1" : term
example (zz1 : Nat) : Nat := zz1
-- control: a free name of the same shape without an index registers
syntax (name := unsafe_x) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
