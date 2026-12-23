-- The stored tactic stands in a macro's template and its text in the use: `foo` hands the
-- `let rec` over, `dx` runs it in a binder.
macro "ty! " x:term : term => `((h : Nat := by exact $x) → Nat)
def foo : ty! (let rec goT : Nat → Nat := fun n => n; goT 1) := fun h => h
section
variable (x : Fin (foo + 1))
def dx : Nat := x.val
end
syntax (name := goY) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
#guard_msgs (drop error) in
syntax (name := goT) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @goT
