def pf (n : Nat) : Nat := n
theorem pf_eq (n : Nat) : pf n = n := rfl
grind_pattern pf_eq => pf n where
  guard ((unsafe (3 : Nat)) = 3)
#guard_msgs (drop error) in
syntax (name := unsafe_5) "zz1" : term
example (zz1 : Nat) : Nat := zz1
-- control: a free name of the same shape without an index registers
syntax (name := unsafe_x) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
