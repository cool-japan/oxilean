-- A tactic macro of the file makes the `let rec`: `g.goT` exists.
macro "recT " x:ident : tactic => `(tactic| let rec $x:ident : Nat → Nat := fun n => n)
def h : Nat := by
  exact 1
def g : Nat := by
  recT goT
  exact goT 1
syntax (name := h.goT) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
#guard_msgs (drop error) in
syntax (name := g.goT) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @g.goT
