-- No macro: the `let rec` a stored tactic writes, run in a binder of a `variable` command, is a
-- constant of the root namespace.
def foo (h : Nat := by exact (let rec goZ : Nat → Nat := fun n => n; goZ 1)) : Nat := h
section
variable (x : Fin (foo + 1))
def dx : Nat := x.val
end
syntax (name := goY) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
#guard_msgs (drop error) in
syntax (name := goZ) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @goZ
