import Lean
-- check7/probes/p7a.lean cases 1-2: defeq and backward_defeq (attrnot rows) validate by isDefEqCareful only (known)
def f1 (n : Nat) : Nat := n
@[defeq] theorem t1 : f1 3 = 3 := rfl
@[backward_defeq] theorem t2 : f1 4 = 4 := rfl
#check t1
