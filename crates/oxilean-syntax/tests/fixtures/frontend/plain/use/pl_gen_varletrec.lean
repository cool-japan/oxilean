-- A `let rec` in a binder of a `variable` command is made by the next definition, below no name.
variable (h : Fin (let rec goX : Nat → Nat := fun n => n; goX 1))
def dx2 (n : Nat) : Nat := n
syntax (name := goFree) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
#guard_msgs (drop error) in
syntax (name := goX) "zz1" : term
example (zz1 : Nat) : Nat := zz1
