import Lean
def cp : Lean.Meta.Sym.Simp.Simproc := fun _ => return .rfl
cbv_simproc_pattern% (Nat.succ (unsafe (3 : Nat))) => cp
#guard_msgs (drop error) in
syntax (name := unsafe_4) "zz1" : term
example (zz1 : Nat) : Nat := zz1
-- control: a free name of the same shape without an index registers
syntax (name := unsafe_x) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
