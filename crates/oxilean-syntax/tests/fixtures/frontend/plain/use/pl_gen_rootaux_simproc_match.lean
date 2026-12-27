import Lean
def sp : Lean.Meta.Simp.Simproc := fun _ => return .continue
simproc_pattern% (Nat.succ (match (3 : Nat) with | 0 => 1 | _ => 2)) => sp
#guard_msgs (drop error) in
syntax (name := match_4) "zz1" : term
example (zz1 : Nat) : Nat := zz1
-- control: a free name of the same shape without an index registers
syntax (name := match_x) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
