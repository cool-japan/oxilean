-- A `let rec` with a name of two components: `q.a.b` exists.
def q : Nat := let rec a.b : Nat → Nat := fun n => n; a.b 1
syntax (name := q.c.b) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
#guard_msgs (drop error) in
syntax (name := q.a.b) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @q.a.b
