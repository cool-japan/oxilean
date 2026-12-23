-- The same with a `let rec` and an uppercase name.
structure S where
  x : Nat
def D : Nat :=
  let rec @[ext] Go (a b : S) (h : a.x = b.x) : a = b := by
    cases a; cases b; cases h; rfl
  1
def e : Nat := 1
where
  gu (a b : S) (h : a.x = b.x) : a = b := by
    cases a; cases b; cases h; rfl
syntax (name := e.Gu_iff) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
#guard_msgs (drop error) in
syntax (name := D.Go_iff) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @D.Go_iff
